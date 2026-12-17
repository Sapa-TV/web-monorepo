import { LOCAL_CATALOG_PATH } from "../config";
import type { CatalogFetch } from "./remote";

export interface LocalArchiveOptions {
	getUrl: () => string;
	fetch: CatalogFetch;
}

export function createLocalArchiveFetcher(
	options: LocalArchiveOptions,
): () => Promise<Uint8Array | null> {
	return async () => {
		const response = await options.fetch(options.getUrl(), {
			method: "GET",
			credentials: "omit",
			cache: "no-store",
		});
		if (!response.ok) return null;
		return new Uint8Array(await response.arrayBuffer());
	};
}

export function localCatalogUrl(getUrl: (path: string) => string): string {
	return getUrl(LOCAL_CATALOG_PATH);
}
