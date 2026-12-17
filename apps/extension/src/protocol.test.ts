import { describe, expect, it } from "vitest";
import { baseManifest, archiveFor } from "./catalog/fixtures";
import type { LoadedCatalog } from "./catalog/loader";
import { decodeCatalogArchive } from "./catalog/archive";
import {
	CatalogMessageCollector,
	catalogChunkMessages,
	catalogStartMessage,
	decodeBase64,
	encodeBase64,
	isCatalogLoadMessage,
	type CatalogOutboundMessage,
} from "./protocol";

function loadedCatalog(): LoadedCatalog {
	const decoded = decodeCatalogArchive(archiveFor(baseManifest()));
	return {
		status: "remote",
		etag: '"etag"',
		manifest: decoded.manifest,
		assets: decoded.assets,
	};
}

function collect(messages: CatalogOutboundMessage[]) {
	const collector = new CatalogMessageCollector();
	let result = null;
	for (const message of messages) {
		result = collector.handle(message) ?? result;
	}
	return result;
}

describe("catalog protocol", () => {
	it("round-trips base64 and detects invalid chunks", () => {
		const bytes = new Uint8Array(200);
		for (let index = 0; index < bytes.length; index += 1) {
			bytes[index] = index;
		}
		expect(Array.from(decodeBase64(encodeBase64(bytes)))).toEqual(
			Array.from(bytes),
		);
		expect(() => decodeBase64("***")).toThrow(/base64/);
	});

	it("streams manifest and assets through the collector", () => {
		const catalog = loadedCatalog();
		const messages: CatalogOutboundMessage[] = [
			catalogStartMessage(catalog),
			...catalogChunkMessages(catalog, 2),
			{ type: "catalog:done" },
		];
		const result = collect(messages);
		expect(result?.status).toBe("remote");
		if (result === null || result.status === "unavailable") return;
		expect(result.manifest).toEqual(catalog.manifest);
		expect(result.etag).toBe('"etag"');
		for (const [path, bytes] of catalog.assets) {
			expect(Array.from(result.assets.get(path) ?? [])).toEqual(
				Array.from(bytes),
			);
		}
	});

	it("handles unavailable and rejects malformed streams", () => {
		expect(
			collect([{ type: "catalog:unavailable", message: "offline" }]),
		).toEqual({ status: "unavailable", message: "offline" });

		const catalog = loadedCatalog();
		const start = catalogStartMessage(catalog);
		const chunk = catalogChunkMessages(catalog, 1000).next().value;
		if (chunk === undefined) throw new Error("expected chunk");

		expect(() => collect([chunk])).toThrow(/before catalog start/);
		expect(() => collect([start, { ...chunk, index: 1 }])).toThrow(
			/out of order/,
		);
		expect(() => collect([start, { type: "catalog:done" }])).toThrow(
			/size does not match/,
		);
		expect(() =>
			new CatalogMessageCollector().handle({ type: "unknown" }),
		).toThrow(/Unknown catalog message/);
	});

	it("validates the load message guard", () => {
		expect(isCatalogLoadMessage({ type: "catalog:load" })).toBe(true);
		expect(isCatalogLoadMessage({ type: "catalog:other" })).toBe(false);
		expect(isCatalogLoadMessage(null)).toBe(false);
	});
});
