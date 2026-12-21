import { describe, expect, it } from "vitest";
import conformance from "../fixtures/manifest-conformance.json";
import { CATALOG_TRANSPORT } from "../generated/transport";
import {
	CatalogValidationError,
	isSafeArchivePath,
	parseCatalogManifest,
} from "./validation";

describe("catalog manifest contract", () => {
	for (const testCase of conformance) {
		it(`${testCase.valid ? "accepts" : "rejects"} ${testCase.name}`, () => {
			if (testCase.valid) {
				expect(parseCatalogManifest(testCase.manifest)).toEqual({
					emotes: testCase.manifest.emotes.map((emote) => {
						const normalized: Record<string, unknown> = {
							code: emote.code,
							path: emote.path,
							format: emote.format,
							animated: emote.animated,
							source: emote.source,
						};
						for (const key of ["alt", "poster", "license", "attribution"]) {
							const value = (emote as Record<string, unknown>)[key];
							if (value !== null && value !== undefined)
								normalized[key] = value;
						}
						return normalized;
					}),
				});
			} else {
				expect(() => parseCatalogManifest(testCase.manifest)).toThrow(
					CatalogValidationError,
				);
			}
		});
	}

	it("rejects more emotes than the contract limit", () => {
		const entries = Array.from(
			{ length: CATALOG_TRANSPORT.limits.maxEmoteCount + 1 },
			(_, index) => ({
				code: `Emote${index}`,
				path: `emotes/${index}.svg`,
				format: "svg",
				animated: false,
				source: "test",
			}),
		);
		expect(() => parseCatalogManifest({ emotes: entries })).toThrow(
			CatalogValidationError,
		);
	});

	it("recognizes only relative archive paths", () => {
		expect(isSafeArchivePath("emotes/wave.svg")).toBe(true);
		for (const path of [
			"",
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
			expect(isSafeArchivePath(path), path).toBe(false);
		}
	});
});
