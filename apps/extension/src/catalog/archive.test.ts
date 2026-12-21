import { describe, expect, it } from "vitest";
import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import { decodeCatalogArchive } from "./archive";
import { archiveFor, baseManifest, zipEntries } from "./fixtures";

describe("decodeCatalogArchive", () => {
	it("reads the manifest and referenced files", async () => {
		const manifest = baseManifest();
		const decoded = await decodeCatalogArchive(archiveFor(manifest));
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

	it("rejects archives with unsafe entry names", async () => {
		const manifest = baseManifest();
		const archive = archiveFor(manifest, {
			"../evil.svg": new Uint8Array([1]),
		});
		await expect(decodeCatalogArchive(archive)).rejects.toThrow(/invalid path/);

		const absolute = archiveFor(manifest, {
			"/evil.svg": new Uint8Array([1]),
		});
		await expect(decodeCatalogArchive(absolute)).rejects.toThrow(
			/invalid path/,
		);

		const externalUrl = archiveFor(manifest, {
			"https://example.com/evil.svg": new Uint8Array([1]),
		});
		await expect(decodeCatalogArchive(externalUrl)).rejects.toThrow(
			/invalid path/,
		);
	});

	it("rejects unreferenced files and paths missing from the manifest", async () => {
		const manifest = baseManifest();
		const extra = archiveFor(manifest, {
			"emotes/extra.svg": new Uint8Array([1]),
		});
		await expect(decodeCatalogArchive(extra)).rejects.toThrow(
			/unreferenced file/,
		);

		const noManifest = zipEntries({
			"emotes/wave.svg": new Uint8Array([1]),
		});
		await expect(decodeCatalogArchive(noManifest)).rejects.toThrow(
			/no manifest/,
		);

		const missingAsset = zipEntries({
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(manifest),
			"emotes/wave.svg": new Uint8Array([1]),
		});
		await expect(decodeCatalogArchive(missingAsset)).rejects.toThrow(
			/missing the file/,
		);

		const missingPoster = zipEntries({
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(manifest),
			"emotes/wave.svg": new Uint8Array([1]),
			"emotes/party.gif": new Uint8Array([2]),
		});
		await expect(decodeCatalogArchive(missingPoster)).rejects.toThrow(
			/missing the file/,
		);
	});

	it("rejects invalid JSON, invalid manifests and non-zip bytes", async () => {
		await expect(
			decodeCatalogArchive(
				zipEntries({
					[CATALOG_TRANSPORT.manifestPath]: "{",
				}),
			),
		).rejects.toThrow(/not valid JSON/);

		const invalidManifest = baseManifest();
		(invalidManifest.emotes[0] as unknown as Record<string, unknown>).path =
			"https://example.com/wave.svg";
		const invalidManifestArchive = zipEntries({
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(invalidManifest),
			"emotes/wave.svg": new Uint8Array([1]),
			"emotes/party.gif": new Uint8Array([2]),
			"emotes/party.png": new Uint8Array([3]),
		});
		await expect(decodeCatalogArchive(invalidManifestArchive)).rejects.toThrow(
			/catalog manifest.*path/,
		);

		await expect(
			decodeCatalogArchive(new Uint8Array([1, 2, 3, 4])),
		).rejects.toThrow(/not a valid ZIP/);
		await expect(decodeCatalogArchive(new Uint8Array())).rejects.toThrow(
			/not a valid ZIP/,
		);
		await expect(decodeCatalogArchive(zipEntries({}))).rejects.toThrow(
			/no manifest/,
		);
	});

	it("rejects archives that exceed contract limits before unpacking", async () => {
		const manifest = baseManifest();
		const limits = CATALOG_TRANSPORT.limits;
		(manifest.emotes[0] as unknown as Record<string, unknown>).path =
			"emotes/huge.svg";
		const oversizedAsset = zipEntries({
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(manifest),
			"emotes/huge.svg": new Uint8Array(limits.maxAssetBytes + 1),
		});
		await expect(decodeCatalogArchive(oversizedAsset)).rejects.toThrow(/bytes/);

		const manyEmotes = {
			emotes: Array.from({ length: 5 }, (_, index) => ({
				code: `Emote${index}`,
				path: `emotes/${index}.svg`,
				format: "svg",
				animated: false,
				source: "test",
			})),
		};
		const files: Record<string, Uint8Array | string> = {
			[CATALOG_TRANSPORT.manifestPath]: JSON.stringify(manyEmotes),
		};
		for (const emote of manyEmotes.emotes) {
			files[emote.path] = new Uint8Array(limits.maxAssetBytes);
		}
		await expect(decodeCatalogArchive(zipEntries(files))).rejects.toThrow(
			/uncompressed bytes/,
		);
	});
});
