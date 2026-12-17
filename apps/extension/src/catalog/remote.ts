import { CATALOG_TIMEOUT_MS } from "../config";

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

export interface RemoteArchive {
	archive: Uint8Array | null;
	etag: string | null;
	notModified: boolean;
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
		if (response.status === 304) {
			return {
				archive: null,
				etag: response.headers.get("etag") ?? options.etag,
				notModified: true,
			};
		}
		if (!response.ok) {
			throw new Error(
				`Catalog request failed with HTTP status ${response.status}.`,
			);
		}
		const archive = new Uint8Array(await response.arrayBuffer());
		return {
			archive,
			etag: response.headers.get("etag"),
			notModified: false,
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
