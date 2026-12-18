import { describe, expect, it } from "vitest";
import { archiveFor, baseManifest } from "./catalog/fixtures";
import { decodeCatalogArchive } from "./catalog/archive";
import type { LoadedCatalog } from "./catalog/loader";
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
	const archive = archiveFor(baseManifest());
	const decoded = decodeCatalogArchive(archive);
	return {
		status: "remote",
		etag: '"etag"',
		manifest: decoded.manifest,
		assets: decoded.assets,
		archive,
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

	it("streams the validated archive and decodes it once", () => {
		const catalog = loadedCatalog();
		const messages: CatalogOutboundMessage[] = [
			catalogStartMessage(catalog),
			...catalogChunkMessages(catalog.archive, 2),
			{ type: "catalog:done" },
		];
		const result = collect(messages);
		expect(result?.status).toBe("remote");
		if (result === null || result.status === "unavailable") return;
		expect(result.manifest).toEqual(catalog.manifest);
		expect(result.etag).toBe('"etag"');
		expect(Array.from(result.archive)).toEqual(Array.from(catalog.archive));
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
		const chunk = catalogChunkMessages(catalog.archive, 1000).next().value;
		if (chunk === undefined) throw new Error("expected chunk");

		expect(() => collect([chunk])).toThrow(/before catalog start/);
		expect(() => collect([{ ...start, byteLength: -1 }])).toThrow(
			/byte length/,
		);
		expect(() =>
			collect([start, { type: "catalog:chunk", data: "***" }]),
		).toThrow(/base64/);
		expect(() => collect([start, { type: "catalog:done" }])).toThrow(
			/size does not match/,
		);
		expect(() => collect([{ ...start, byteLength: 1 }, chunk])).toThrow(
			/size does not match/,
		);
		expect(() => collect([start, start])).toThrow(/started twice/);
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
