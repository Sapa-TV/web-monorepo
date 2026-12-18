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
	archive: Uint8Array;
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
	warn?: (message: string) => void;
}

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

export async function loadCatalog(
	dependencies: LoadCatalogDependencies,
): Promise<CatalogLoadResult> {
	const warn =
		dependencies.warn ?? ((message: string) => console.warn(message));
	const failures: string[] = [];

	let cached: CachedCatalog | null = null;
	try {
		cached = await dependencies.cache.get();
	} catch (error) {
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
		});
		if (remote.notModified) {
			if (cached === null) {
				throw new Error(
					"Catalog server returned 304 without a cached archive.",
				);
			}
			const decoded = decodeCatalogArchive(cached.archive);
			return {
				status: "cached",
				manifest: decoded.manifest,
				assets: decoded.assets,
				archive: cached.archive,
				etag: cached.etag ?? remote.etag,
			};
		}
		if (remote.archive === null) {
			throw new Error("Catalog response had no archive body.");
		}
		const decoded = decodeCatalogArchive(remote.archive);
		try {
			await dependencies.cache.set({
				archive: remote.archive,
				etag: remote.etag,
			});
		} catch (error) {
			const message = `catalog cache write failed: ${errorMessage(error)}`;
			failures.push(message);
			warn(message);
		}
		return {
			status: "remote",
			manifest: decoded.manifest,
			assets: decoded.assets,
			archive: remote.archive,
			etag: remote.etag,
		};
	} catch (error) {
		const message = `catalog remote source failed: ${errorMessage(error)}`;
		failures.push(message);
		warn(message);
	}

	if (cached !== null) {
		try {
			const decoded = decodeCatalogArchive(cached.archive);
			return {
				status: "cached",
				manifest: decoded.manifest,
				assets: decoded.assets,
				archive: cached.archive,
				etag: cached.etag,
			};
		} catch (error) {
			const message = `catalog cached source failed: ${errorMessage(error)}`;
			failures.push(message);
			warn(message);
		}
	}

	try {
		const localArchive = await dependencies.fetchLocal();
		if (localArchive !== null) {
			const decoded = decodeCatalogArchive(localArchive);
			return {
				status: "local",
				manifest: decoded.manifest,
				assets: decoded.assets,
				archive: localArchive,
				etag: null,
			};
		}
		failures.push("catalog local source is not bundled");
	} catch (error) {
		const message = `catalog local source failed: ${errorMessage(error)}`;
		failures.push(message);
		warn(message);
	}

	return {
		status: "unavailable",
		message: failures.join(" "),
	};
}
