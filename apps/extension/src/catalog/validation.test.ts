import { describe, expect, it } from "vitest";
import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import {
	CatalogValidationError,
	isSafeArchivePath,
	validateManifest,
} from "./validation";
import { baseManifest } from "./fixtures";

describe("validateManifest", () => {
	it("accepts a complete manifest", () => {
		const manifest = baseManifest();
		expect(validateManifest(manifest)).toEqual(manifest);
	});

	it("rejects broken required fields", () => {
		const manifest = baseManifest();
		manifest.emotes[0].code = "";
		expect(() => validateManifest(manifest)).toThrow(CatalogValidationError);

		const missingSource = baseManifest();
		const entry = missingSource.emotes[0] as unknown as Record<string, unknown>;
		delete entry.source;
		expect(() => validateManifest(missingSource)).toThrow(/must be a string/);

		const badFormat = baseManifest();
		(badFormat.emotes[0] as unknown as Record<string, unknown>).format = "bmp";
		expect(() => validateManifest(badFormat)).toThrow(/supported emote format/);

		const badAnimated = baseManifest();
		(badAnimated.emotes[0] as unknown as Record<string, unknown>).animated =
			"yes";
		expect(() => validateManifest(badAnimated)).toThrow(/boolean/);

		const badAlt = baseManifest();
		(badAlt.emotes[0] as unknown as Record<string, unknown>).alt = 7;
		expect(() => validateManifest(badAlt)).toThrow(/alt/);

		const badPoster = baseManifest();
		(badPoster.emotes[0] as unknown as Record<string, unknown>).poster = 7;
		expect(() => validateManifest(badPoster)).toThrow(/poster/);
	});

	it("treats explicit null as an absent nullable optional field", () => {
		const manifest = baseManifest();
		const first = manifest.emotes[0] as unknown as Record<string, unknown>;
		first.alt = null;
		first.license = null;
		first.attribution = null;
		first.poster = null;
		expect(validateManifest(manifest)).toEqual(baseManifest());
	});

	it("rejects non-object and missing fields", () => {
		expect(() => validateManifest(null)).toThrow(CatalogValidationError);
		expect(() => validateManifest({ version: "1" })).toThrow(/emotes/);
		expect(() => validateManifest({ version: 1, emotes: [] })).toThrow(
			/version/,
		);
	});

	it("rejects duplicate codes and paths", () => {
		const duplicateCodes = baseManifest();
		duplicateCodes.emotes[1].code = duplicateCodes.emotes[0].code;
		expect(() => validateManifest(duplicateCodes)).toThrow(/Duplicate emote/);

		const duplicatePaths = baseManifest();
		duplicatePaths.emotes[1].path = duplicatePaths.emotes[0].path;
		expect(() => validateManifest(duplicatePaths)).toThrow(
			/Duplicate archive path/,
		);

		const posterCollision = baseManifest();
		posterCollision.emotes[1].poster = posterCollision.emotes[0].path;
		expect(() => validateManifest(posterCollision)).toThrow(
			/Duplicate archive path/,
		);
	});

	it("rejects external, absolute and traversal paths", () => {
		for (const path of [
			"https://example.com/emote.svg",
			"/emotes/emote.svg",
			"../emote.svg",
			"emotes/../../emote.svg",
			"emotes\\emote.svg",
			"emotes/./emote.svg",
			"emotes//emote.svg",
			"emotes/emote.svg?x=1",
			"emotes/emote.svg#frag",
			"emotes/emote\u0000.svg",
		]) {
			const manifest = baseManifest();
			(manifest.emotes[0] as unknown as Record<string, unknown>).path = path;
			expect(() => validateManifest(manifest), path).toThrow(
				CatalogValidationError,
			);
		}
	});

	it("rejects paths that point to the manifest", () => {
		const manifest = baseManifest();
		(manifest.emotes[0] as unknown as Record<string, unknown>).path =
			CATALOG_TRANSPORT.manifestPath;
		expect(() => validateManifest(manifest)).toThrow(/manifest/);

		const poster = baseManifest();
		(poster.emotes[0] as unknown as Record<string, unknown>).poster =
			CATALOG_TRANSPORT.manifestPath;
		expect(() => validateManifest(poster)).toThrow(/manifest/);
	});
});

describe("isSafeArchivePath", () => {
	it("matches the archive path rules", () => {
		expect(isSafeArchivePath("emotes/wave.svg")).toBe(true);
		expect(isSafeArchivePath("")).toBe(false);
		expect(isSafeArchivePath("https://example.com/a.svg")).toBe(false);
		expect(isSafeArchivePath("../a.svg")).toBe(false);
		expect(isSafeArchivePath("a/../b.svg")).toBe(false);
		expect(isSafeArchivePath("a//b.svg")).toBe(false);
		expect(isSafeArchivePath("a/b.svg/")).toBe(false);
	});
});
