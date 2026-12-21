import { describe, expect, it } from "vitest";
import { baseManifest } from "../catalog/fixtures";
import { createContentCatalog, type ContentCatalog } from "./catalog-state";

function catalog(
	createUrl: (blob: Blob) => string,
	revokeUrl: (url: string) => void,
): ContentCatalog {
	return createContentCatalog(
		{
			status: "cached",
			etag: '"e"',
			manifest: baseManifest(),
			assets: new Map([
				["emotes/wave.svg", new Uint8Array([1])],
				["emotes/party.gif", new Uint8Array([2])],
			]),
		},
		createUrl,
		revokeUrl,
	);
}

describe("content catalog lifecycle", () => {
	it("creates typed object URLs for delivered assets", () => {
		const types: string[] = [];
		const result = catalog(
			(blob) => {
				types.push(blob.type);
				return "blob:test";
			},
			() => {},
		);
		expect(result.status).toBe("cached");
		expect(result.assets.get("emotes/wave.svg")).toEqual({
			bytes: new Uint8Array([1]),
			url: "blob:test",
		});
		expect(types).toEqual(["image/svg+xml", "image/gif"]);
	});

	it("revokes every object URL once when replaced or disposed", () => {
		const revoked: string[] = [];
		let counter = 0;
		const result = catalog(
			() => `blob:${++counter}`,
			(url) => revoked.push(url),
		);
		result.dispose();
		result.dispose();
		expect(revoked).toEqual(["blob:1", "blob:2"]);
		expect(result.assets.size).toBe(0);
	});
});
