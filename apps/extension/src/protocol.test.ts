import { describe, expect, it } from "vitest";
import { baseManifest } from "./catalog/fixtures";
import type { CatalogLoadResult, LoadedCatalog } from "./catalog/loader";
import {
	CatalogMessageCollector,
	catalogAssetChunkMessages,
	catalogStartMessage,
	decodeBase64,
	encodeBase64,
	isCatalogAckMessage,
	isCatalogLoadMessage,
	sendCatalogSnapshot,
	type CatalogAckMessage,
	type CatalogOutboundMessage,
	type CatalogTransferPort,
} from "./protocol";

class FakeTransferPort implements CatalogTransferPort {
	private messageListeners = new Set<(message: unknown) => void>();
	private disconnectListeners = new Set<() => void>();
	readonly sent: unknown[] = [];
	disconnected = false;
	onPost: ((message: unknown) => void) | undefined;

	postMessage(message: unknown): void {
		if (this.disconnected) throw new Error("port closed");
		this.sent.push(message);
		this.onPost?.(message);
	}

	receive(message: unknown): void {
		for (const listener of [...this.messageListeners]) listener(message);
	}

	close(): void {
		this.disconnected = true;
		for (const listener of [...this.disconnectListeners]) listener();
	}

	onMessage = {
		addListener: (listener: (message: unknown) => void) => {
			this.messageListeners.add(listener);
		},
		removeListener: (listener: (message: unknown) => void) => {
			this.messageListeners.delete(listener);
		},
	};

	onDisconnect = {
		addListener: (listener: () => void) => {
			this.disconnectListeners.add(listener);
		},
		removeListener: (listener: () => void) => {
			this.disconnectListeners.delete(listener);
		},
	};
}

function loadedCatalog(): LoadedCatalog {
	const manifest = baseManifest();
	return {
		status: "remote",
		etag: '"etag"',
		manifest,
		assets: new Map([
			["emotes/wave.svg", new Uint8Array([1, 2, 3])],
			["emotes/party.gif", new Uint8Array([4, 5, 6, 7])],
			["emotes/party.png", new Uint8Array([8, 9])],
		]),
	};
}

function collect(messages: CatalogOutboundMessage[]) {
	const collector = new CatalogMessageCollector();
	let result: CatalogLoadResult | null = null;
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

	it("streams validated assets with acknowledgements and no archive", async () => {
		const catalog = loadedCatalog();
		const port = new FakeTransferPort();
		const acks: CatalogAckMessage[] = [];
		let result: CatalogLoadResult | null = null;
		const collector = new CatalogMessageCollector((ack) => {
			acks.push(ack);
			port.receive(ack);
		});
		port.onPost = (message) => {
			const handled = collector.handle(message);
			if (handled !== null) result = handled;
		};

		await sendCatalogSnapshot(port, catalog, {
			chunkSize: 2,
			timeoutMs: 200,
		});

		expect(result).not.toBeNull();
		if (
			result === null ||
			(result as CatalogLoadResult).status === "unavailable"
		) {
			return;
		}
		const loaded = result as LoadedCatalog;
		expect(loaded.status).toBe("remote");
		expect(loaded.etag).toBe('"etag"');
		expect(loaded.manifest).toEqual(catalog.manifest);
		expect("archive" in loaded).toBe(false);
		for (const [path, bytes] of catalog.assets) {
			expect(Array.from(loaded.assets.get(path) ?? [])).toEqual(
				Array.from(bytes),
			);
		}
		expect(acks).toEqual([
			{ type: "catalog:ack", path: "emotes/wave.svg", offset: 0 },
			{ type: "catalog:ack", path: "emotes/wave.svg", offset: 2 },
			{ type: "catalog:ack", path: "emotes/party.gif", offset: 0 },
			{ type: "catalog:ack", path: "emotes/party.gif", offset: 2 },
			{ type: "catalog:ack", path: "emotes/party.png", offset: 0 },
		]);
	});

	it("handles unavailable and rejects malformed streams", () => {
		expect(
			collect([{ type: "catalog:unavailable", message: "offline" }]),
		).toEqual({ status: "unavailable", message: "offline" });

		const catalog = loadedCatalog();
		const start = catalogStartMessage(catalog);
		const chunk = catalogAssetChunkMessages(
			"emotes/wave.svg",
			new Uint8Array([1, 2, 3]),
			2,
		).next().value;
		if (chunk === undefined) throw new Error("expected chunk");

		expect(() => collect([chunk])).toThrow(/before catalog start/);
		expect(() => collect([{ ...start, status: "bad" as never }])).toThrow(
			/invalid status/,
		);
		expect(() =>
			collect([
				{ ...start, assets: [{ path: "emotes/wave.svg", byteLength: -1 }] },
			]),
		).toThrow(/asset list does not match|invalid byte length/);
		expect(() =>
			collect([start, { ...chunk, path: "emotes/unknown.svg" }]),
		).toThrow(/unknown asset/);
		expect(() => collect([start, { ...chunk, offset: 1 }])).toThrow(
			/out of order/,
		);
		expect(() => collect([start, { ...chunk, data: "***" }])).toThrow(/base64/);
		expect(() => collect([start, { ...chunk, data: "" }])).toThrow(
			/invalid chunk size/,
		);
		expect(() => collect([start, { type: "catalog:done" }])).toThrow(
			/incomplete/,
		);
		expect(() => collect([{ ...start, assets: [] }, { ...chunk }])).toThrow(
			/asset list does not match/,
		);
		expect(() =>
			collect([
				start,
				{ ...chunk, offset: 0, data: encodeBase64(new Uint8Array(4)) },
			]),
		).toThrow(/exceeds its byte length/);
		expect(() => collect([start, start])).toThrow(/started twice/);
		expect(() =>
			new CatalogMessageCollector().handle({ type: "unknown" }),
		).toThrow(/Unknown catalog message/);

		const partial = new CatalogMessageCollector();
		partial.handle(start);
		expect(() =>
			partial.handle({ type: "catalog:unavailable", message: "lost" }),
		).toThrow(/after the stream started/);

		const finishedMessages: CatalogOutboundMessage[] = [
			start,
			...catalogAssetChunkMessages(
				"emotes/wave.svg",
				new Uint8Array([1, 2, 3]),
				3,
			),
			...catalogAssetChunkMessages(
				"emotes/party.gif",
				new Uint8Array([4, 5, 6, 7]),
				4,
			),
			...catalogAssetChunkMessages(
				"emotes/party.png",
				new Uint8Array([8, 9]),
				2,
			),
			{ type: "catalog:done" },
		];
		const doneCollector = new CatalogMessageCollector();
		let doneResult: CatalogLoadResult | null = null;
		for (const message of finishedMessages) {
			doneResult = doneCollector.handle(message) ?? doneResult;
		}
		expect(doneResult?.status).toBe("remote");
		expect(() => doneCollector.handle({ type: "catalog:done" })).toThrow(
			/already finished/,
		);
	});

	it("rejects a snapshot sender when acknowledgements stop or the port closes", async () => {
		const catalog = loadedCatalog();
		const silent = new FakeTransferPort();
		await expect(
			sendCatalogSnapshot(silent, catalog, { chunkSize: 2, timeoutMs: 10 }),
		).rejects.toThrow(/timed out/);

		const closing = new FakeTransferPort();
		closing.onPost = () => closing.close();
		await expect(
			sendCatalogSnapshot(closing, catalog, { chunkSize: 2, timeoutMs: 50 }),
		).rejects.toThrow(/connection closed/);
	});

	it("validates inbound message guards", () => {
		expect(isCatalogLoadMessage({ type: "catalog:load" })).toBe(true);
		expect(isCatalogLoadMessage({ type: "catalog:other" })).toBe(false);
		expect(isCatalogLoadMessage(null)).toBe(false);
		expect(
			isCatalogAckMessage({
				type: "catalog:ack",
				path: "emotes/wave.svg",
				offset: 0,
			}),
		).toBe(true);
		expect(
			isCatalogAckMessage({
				type: "catalog:ack",
				path: "emotes/wave.svg",
				offset: -1,
			}),
		).toBe(false);
	});
});
