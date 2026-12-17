import { strToU8, zipSync } from "fflate";
import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import type { EmoteCatalogManifest } from "@sapa-tv-ru/catalog-contract";

export function zipEntries(
	entries: Record<string, Uint8Array | string>,
): Uint8Array {
	const normalized: Record<string, Uint8Array> = {};
	for (const [path, value] of Object.entries(entries)) {
		normalized[path] = typeof value === "string" ? strToU8(value) : value;
	}
	return zipSync(normalized);
}

export function baseManifest(): EmoteCatalogManifest {
	return {
		version: "test-1",
		emotes: [
			{
				code: "Wave",
				path: "emotes/wave.svg",
				format: "svg",
				animated: false,
				source: "test",
			},
			{
				code: "Party",
				path: "emotes/party.gif",
				poster: "emotes/party.png",
				format: "gif",
				animated: true,
				source: "test",
			},
		],
	};
}

export function archiveFor(
	manifest: EmoteCatalogManifest = baseManifest(),
	extra: Record<string, Uint8Array | string> = {},
): Uint8Array {
	const entries: Record<string, Uint8Array | string> = {
		[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(manifest),
	};
	for (const emote of manifest.emotes) {
		if (typeof emote.path === "string") {
			entries[emote.path] = new Uint8Array([1, 2, 3]);
		}
		if (emote.poster !== undefined && typeof emote.poster === "string") {
			entries[emote.poster] = new Uint8Array([4, 5, 6]);
		}
	}
	Object.assign(entries, extra);
	return zipEntries(entries);
}
