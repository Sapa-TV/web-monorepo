import type { EmoteCatalogManifest } from "@sapa-tv-ru/catalog-contract";
import { decodeCatalogArchive } from "./archive";
import type { CachedCatalog, CatalogCache } from "./cache";
import { fetchRemoteArchive, type CatalogFetch } from "./remote";
import { CATALOG_TIMEOUT_MS } from "../config";

export type AvailableCatalogStatus = "remote" | "cached" | "local";
export type CatalogStatus = AvailableCatalogStatus | "unavailable";

export interface LoadedCatalog {
	status: AvailableCatalogStatus;
	manifest: EmoteCatalogManifest;
	assets: Map<string, Uint8Array>;
	etag: string | null;
}

export interface UnavailableCatalog {
	status: "unavailable";
	message: string;
}

export type CatalogLoadResult = LoadedCatalog | UnavailableCatalog;

export interface LoadCatalogDependencies {
	catalogUrl: string;
	fetch: CatalogFetch;
	cache: CatalogCache;
	fetchLocal: () => Promise<Uint8Array | null>;
	timeoutMs?: number;
	signal?: AbortSignal;
	warn?: (message: string) => void;
}

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

function canceledError(): Error {
	return new Error("Catalog load was canceled.");
}

function throwIfAborted(signal: AbortSignal | undefined): void {
	if (signal?.aborted) throw canceledError();
}

export async function loadCatalog(
	dependencies: LoadCatalogDependencies,
): Promise<CatalogLoadResult> {
	const warn =
		dependencies.warn ?? ((message: string) => console.warn(message));
	const failures: string[] = [];
	const { signal } = dependencies;
	throwIfAborted(signal);

	let cached: CachedCatalog | null = null;
	try {
		cached = await dependencies.cache.get(dependencies.catalogUrl);
		throwIfAborted(signal);
	} catch (error) {
		if (signal?.aborted) throw canceledError();
		const message = `catalog cache read failed: ${errorMessage(error)}`;
		failures.push(message);
		warn(message);
	}

	try {
		const remote = await fetchRemoteArchive({
			url: dependencies.catalogUrl,
			fetch: dependencies.fetch,
			etag: cached?.etag ?? null,
			timeoutMs: dependencies.timeoutMs ?? CATALOG_TIMEOUT_MS,
			signal,
		});
		throwIfAborted(signal);
		if (remote.kind === "not-modified") {
			if (cached === null) {
				throw new Error(
					"Catalog server returned 304 without a cached archive.",
				);
			}
			const decoded = await decodeCatalogArchive(cached.archive);
			throwIfAborted(signal);
			return {
				status: "cached",
				manifest: decoded.manifest,
				assets: decoded.assets,
				etag: cached.etag ?? remote.etag,
			};
		}
		const decoded = await decodeCatalogArchive(remote.archive);
		throwIfAborted(signal);
		try {
			await dependencies.cache.set(dependencies.catalogUrl, {
				archive: remote.archive,
				etag: remote.etag,
			});
		} catch (error) {
			const message = `catalog cache write failed: ${errorMessage(error)}`;
			failures.push(message);
			warn(message);
		}
		throwIfAborted(signal);
		return {
			status: "remote",
			manifest: decoded.manifest,
			assets: decoded.assets,
			etag: remote.etag,
		};
	} catch (error) {
		if (signal?.aborted) throw canceledError();
		const message = `catalog remote source failed: ${errorMessage(error)}`;
		failures.push(message);
		warn(message);
	}

	if (cached !== null) {
		try {
			const decoded = await decodeCatalogArchive(cached.archive);
			throwIfAborted(signal);
			return {
				status: "cached",
				manifest: decoded.manifest,
				assets: decoded.assets,
				etag: cached.etag,
			};
		} catch (error) {
			if (signal?.aborted) throw canceledError();
			const message = `catalog cached source failed: ${errorMessage(error)}`;
			failures.push(message);
			warn(message);
		}
	}

	try {
		const localArchive = await dependencies.fetchLocal();
		throwIfAborted(signal);
		if (localArchive !== null) {
			const decoded = await decodeCatalogArchive(localArchive);
			throwIfAborted(signal);
			return {
				status: "local",
				manifest: decoded.manifest,
				assets: decoded.assets,
				etag: null,
			};
		}
		failures.push("catalog local source is not bundled");
	} catch (error) {
		if (signal?.aborted) throw canceledError();
		const message = `catalog local source failed: ${errorMessage(error)}`;
		failures.push(message);
		warn(message);
	}

	return {
		status: "unavailable",
		message: failures.join(" "),
	};
}
