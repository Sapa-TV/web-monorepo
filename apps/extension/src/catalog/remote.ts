import {
	CATALOG_TRANSPORT,
	CatalogValidationError,
} from "@sapa-tv-ru/catalog-contract";
import { CATALOG_TIMEOUT_MS } from "../config";

const EXPECTED_TRANSPORT_VERSION = String(CATALOG_TRANSPORT.version);
const EXPECTED_MEDIA_TYPE = CATALOG_TRANSPORT.mediaType;

export interface CatalogFetchResponse {
	status: number;
	ok: boolean;
	headers: { get(name: string): string | null };
	body?: ReadableStream<Uint8Array> | null;
	arrayBuffer(): Promise<ArrayBuffer>;
}

export type CatalogFetch = (
	url: string,
	init: RequestInit,
) => Promise<CatalogFetchResponse>;

export interface RemoteArchiveOptions {
	url: string;
	fetch: CatalogFetch;
	etag: string | null;
	timeoutMs?: number;
	maxArchiveBytes?: number;
	signal?: AbortSignal;
}

export type RemoteArchive =
	| {
			kind: "modified";
			archive: Uint8Array;
			etag: string | null;
	  }
	| {
			kind: "not-modified";
			etag: string | null;
	  };

async function readLimitedBody(
	response: CatalogFetchResponse,
	maxBytes: number,
): Promise<Uint8Array> {
	const declared = response.headers.get("content-length");
	if (declared !== null) {
		const length = Number(declared);
		if (Number.isFinite(length) && length > maxBytes) {
			throw new CatalogValidationError(
				`Catalog archive exceeds ${maxBytes} bytes.`,
			);
		}
	}
	if (response.body === undefined || response.body === null) {
		const bytes = new Uint8Array(await response.arrayBuffer());
		if (bytes.length > maxBytes) {
			throw new CatalogValidationError(
				`Catalog archive exceeds ${maxBytes} bytes.`,
			);
		}
		return bytes;
	}
	const reader = response.body.getReader();
	const chunks: Uint8Array[] = [];
	let total = 0;
	try {
		for (;;) {
			const { done, value } = await reader.read();
			if (done) break;
			total += value.byteLength;
			if (total > maxBytes) {
				await reader.cancel();
				throw new CatalogValidationError(
					`Catalog archive exceeds ${maxBytes} bytes.`,
				);
			}
			chunks.push(value);
		}
	} finally {
		reader.releaseLock();
	}
	const bytes = new Uint8Array(total);
	let offset = 0;
	for (const chunk of chunks) {
		bytes.set(chunk, offset);
		offset += chunk.byteLength;
	}
	return bytes;
}

export async function fetchRemoteArchive(
	options: RemoteArchiveOptions,
): Promise<RemoteArchive> {
	let parsed: URL;
	try {
		parsed = new URL(options.url);
	} catch {
		throw new Error("Catalog URL must be an absolute URL.");
	}
	if (parsed.protocol !== "https:" && parsed.protocol !== "http:") {
		throw new Error("Catalog URL must use http or https.");
	}

	const timeoutMs = options.timeoutMs ?? CATALOG_TIMEOUT_MS;
	const maxArchiveBytes =
		options.maxArchiveBytes ?? CATALOG_TRANSPORT.limits.maxArchiveBytes;
	const controller = new AbortController();
	let timedOut = false;
	const timer = setTimeout(() => {
		timedOut = true;
		controller.abort();
	}, timeoutMs);
	const abortFromParent = (): void => controller.abort();
	if (options.signal?.aborted) {
		controller.abort();
	} else {
		options.signal?.addEventListener("abort", abortFromParent, { once: true });
	}
	const headers: Record<string, string> = {};
	if (options.etag !== null && options.etag.trim() !== "") {
		headers["If-None-Match"] = options.etag;
	}

	try {
		const response = await options.fetch(options.url, {
			method: "GET",
			credentials: "omit",
			cache: "no-store",
			headers,
			signal: controller.signal,
		});
		if (response.status !== 304 && !response.ok) {
			throw new Error(
				`Catalog request failed with HTTP status ${response.status}.`,
			);
		}
		const version = response.headers
			.get(CATALOG_TRANSPORT.versionHeader)
			?.trim();
		if (version !== EXPECTED_TRANSPORT_VERSION) {
			throw new CatalogValidationError(
				`Catalog transport version must be ${EXPECTED_TRANSPORT_VERSION}.`,
			);
		}
		if (response.status === 304) {
			return {
				kind: "not-modified",
				etag: response.headers.get("etag") ?? options.etag,
			};
		}
		const mediaType =
			response.headers
				.get("content-type")
				?.split(";")[0]
				?.trim()
				.toLowerCase() ?? "";
		if (mediaType !== EXPECTED_MEDIA_TYPE) {
			throw new CatalogValidationError(
				`Catalog media type must be ${EXPECTED_MEDIA_TYPE}.`,
			);
		}
		const archive = await readLimitedBody(response, maxArchiveBytes);
		return {
			kind: "modified",
			archive,
			etag: response.headers.get("etag"),
		};
	} catch (error) {
		if (options.signal?.aborted) {
			throw new Error("Catalog request was canceled.");
		}
		if (timedOut) {
			throw new Error(`Catalog request timed out after ${timeoutMs} ms.`);
		}
		throw error;
	} finally {
		clearTimeout(timer);
		options.signal?.removeEventListener("abort", abortFromParent);
	}
}
