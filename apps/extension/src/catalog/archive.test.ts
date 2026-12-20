import { describe, expect, it } from "vitest";
import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import { decodeCatalogArchive } from "./archive";
import { archiveFor, baseManifest, zipEntries } from "./fixtures";

describe("decodeCatalogArchive", () => {
	it("reads the manifest and referenced files", () => {
		const manifest = baseManifest();
		const decoded = decodeCatalogArchive(archiveFor(manifest));
		expect(decoded.manifest).toEqual(manifest);
		expect(Array.from(decoded.assets.keys())).toEqual([
			"emotes/wave.svg",
			"emotes/party.gif",
			"emotes/party.png",
		]);
		expect(Array.from(decoded.assets.get("emotes/party.png") ?? [])).toEqual([
			4, 5, 6,
		]);
	});

	it("rejects archives with unsafe entry names", () => {
		const manifest = baseManifest();
		const archive = archiveFor(manifest, {
			"../evil.svg": new Uint8Array([1]),
		});
		expect(() => decodeCatalogArchive(archive)).toThrow(/invalid path/);

		const absolute = archiveFor(manifest, {
			"/evil.svg": new Uint8Array([1]),
		});
		expect(() => decodeCatalogArchive(absolute)).toThrow(/invalid path/);

		const externalUrl = archiveFor(manifest, {
			"https://example.com/evil.svg": new Uint8Array([1]),
		});
		expect(() => decodeCatalogArchive(externalUrl)).toThrow(/invalid path/);
	});

	it("rejects missing manifest and missing assets", () => {
		const manifest = baseManifest();
		const noManifest = zipEntries({
			"emotes/wave.svg": new Uint8Array([1]),
		});
		expect(() => decodeCatalogArchive(noManifest)).toThrow(/no manifest/);

		const missingAsset = zipEntries({
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(manifest),
			"emotes/wave.svg": new Uint8Array([1]),
		});
		expect(() => decodeCatalogArchive(missingAsset)).toThrow(
			/missing the file/,
		);

		const missingPoster = zipEntries({
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(manifest),
			"emotes/wave.svg": new Uint8Array([1]),
			"emotes/party.gif": new Uint8Array([2]),
		});
		expect(() => decodeCatalogArchive(missingPoster)).toThrow(
			/missing the file/,
		);
	});

	it("rejects invalid JSON, invalid manifests and non-zip bytes", () => {
		expect(() =>
			decodeCatalogArchive(
				zipEntries({
					[CATALOG_TRANSPORT.manifestPath]: "{",
				}),
			),
		).toThrow(/not valid JSON/);

		const invalidManifest = baseManifest();
		(invalidManifest.emotes[0] as unknown as Record<string, unknown>).path =
			"https://example.com/wave.svg";
		const invalidManifestArchive = zipEntries({
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(invalidManifest),
			"emotes/wave.svg": new Uint8Array([1]),
			"emotes/party.gif": new Uint8Array([2]),
			"emotes/party.png": new Uint8Array([3]),
		});
		expect(() => decodeCatalogArchive(invalidManifestArchive)).toThrow(
			/relative archive path/,
		);

		expect(() => decodeCatalogArchive(new Uint8Array([1, 2, 3, 4]))).toThrow(
			/not a valid ZIP/,
		);
		expect(() => decodeCatalogArchive(new Uint8Array())).toThrow(
			/not a valid ZIP/,
		);
		expect(() => decodeCatalogArchive(zipEntries({}))).toThrow(/no manifest/);
	});
});
