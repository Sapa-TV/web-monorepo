import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import { CATALOG_TIMEOUT_MS } from "../config";
import { CatalogValidationError } from "./validation";

const EXPECTED_TRANSPORT_VERSION = String(CATALOG_TRANSPORT.version);
const EXPECTED_MEDIA_TYPE = CATALOG_TRANSPORT.mediaType;

export interface CatalogFetchResponse {
	status: number;
	ok: boolean;
	headers: { get(name: string): string | null };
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
	const controller = new AbortController();
	const timer = setTimeout(() => controller.abort(), timeoutMs);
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
		const archive = new Uint8Array(await response.arrayBuffer());
		return {
			kind: "modified",
			archive,
			etag: response.headers.get("etag"),
		};
	} catch (error) {
		if (controller.signal.aborted) {
			throw new Error(`Catalog request timed out after ${timeoutMs} ms.`);
		}
		throw error;
	} finally {
		clearTimeout(timer);
	}
}
