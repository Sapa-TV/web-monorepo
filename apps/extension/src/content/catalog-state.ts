import type { EmoteCatalogManifest } from "@sapa-tv-ru/catalog-contract";
import type { AvailableCatalogStatus, LoadedCatalog } from "../catalog/loader";

export interface ContentCatalogAsset {
	bytes: Uint8Array;
	url: string;
}

export interface ContentCatalog {
	status: AvailableCatalogStatus;
	etag: string | null;
	manifest: EmoteCatalogManifest;
	assets: Map<string, ContentCatalogAsset>;
	dispose(): void;
}

export function contentTypeForPath(path: string): string {
	const lower = path.toLowerCase();
	if (lower.endsWith(".svg")) return "image/svg+xml";
	if (lower.endsWith(".webp")) return "image/webp";
	if (lower.endsWith(".gif")) return "image/gif";
	if (lower.endsWith(".apng")) return "image/apng";
	if (lower.endsWith(".png")) return "image/png";
	return "application/octet-stream";
}

export function createContentCatalog(
	result: LoadedCatalog,
	createObjectUrl: (blob: Blob) => string = (blob) => URL.createObjectURL(blob),
	revokeObjectUrl: (url: string) => void = (url) => URL.revokeObjectURL(url),
): ContentCatalog {
	const assets = new Map<string, ContentCatalogAsset>();
	for (const [path, bytes] of result.assets) {
		const url = createObjectUrl(
			new Blob([bytes.slice()], { type: contentTypeForPath(path) }),
		);
		assets.set(path, { bytes, url });
	}
	let disposed = false;
	return {
		status: result.status,
		etag: result.etag,
		manifest: result.manifest,
		assets,
		dispose: () => {
			if (disposed) return;
			disposed = true;
			for (const asset of assets.values()) revokeObjectUrl(asset.url);
			assets.clear();
		},
	};
}
