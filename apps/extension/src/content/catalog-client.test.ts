import { describe, expect, it } from "vitest";
import {
	requestCatalogFromBackground,
	type CatalogPort,
} from "./catalog-client";
import { baseManifest } from "../catalog/fixtures";
import type { LoadedCatalog } from "../catalog/loader";
import {
	catalogAssetChunkMessages,
	catalogStartMessage,
	manifestAssetPaths,
	type CatalogOutboundMessage,
} from "../protocol";

class FakePort implements CatalogPort {
	private messageListeners: Array<(message: unknown) => void> = [];
	private disconnectListeners: Array<() => void> = [];
	readonly sent: unknown[] = [];
	disconnected = false;
	private readonly response: (message: unknown) => CatalogOutboundMessage[];
	private readonly autoResponse: boolean;

	constructor(
		response: (message: unknown) => CatalogOutboundMessage[] = () => [],
		autoResponse = true,
	) {
		this.response = response;
		this.autoResponse = autoResponse;
	}

	postMessage(message: unknown): void {
		this.sent.push(message);
		if (!this.autoResponse) return;
		for (const reply of this.response(message)) {
			for (const listener of this.messageListeners) listener(reply);
		}
	}

	disconnect(): void {
		this.disconnected = true;
	}

	close(): void {
		for (const listener of this.disconnectListeners) listener();
	}

	onMessage = {
		addListener: (listener: (message: unknown) => void) => {
			this.messageListeners.push(listener);
		},
	};

	onDisconnect = {
		addListener: (listener: () => void) => {
			this.disconnectListeners.push(listener);
		},
	};
}

function loadedCatalog(): LoadedCatalog {
	return {
		status: "remote",
		etag: '"etag"',
		manifest: baseManifest(),
		assets: new Map([
			["emotes/wave.svg", new Uint8Array([1, 2, 3])],
			["emotes/party.gif", new Uint8Array([4, 5, 6, 7])],
			["emotes/party.png", new Uint8Array([8, 9])],
		]),
	};
}

function streamMessages(catalog: LoadedCatalog): CatalogOutboundMessage[] {
	const messages: CatalogOutboundMessage[] = [catalogStartMessage(catalog)];
	for (const path of manifestAssetPaths(catalog.manifest)) {
		const bytes = catalog.assets.get(path);
		if (bytes === undefined) throw new Error("missing fixture asset");
		messages.push(...catalogAssetChunkMessages(path, bytes, 2));
	}
	messages.push({ type: "catalog:done" });
	return messages;
}

describe("requestCatalogFromBackground", () => {
	it("reassembles assets from the background port and acknowledges chunks", async () => {
		const catalog = loadedCatalog();
		const port = new FakePort((message) => {
			if (
				typeof message !== "object" ||
				message === null ||
				!("type" in message) ||
				message.type !== "catalog:load"
			) {
				return [];
			}
			return streamMessages(catalog);
		});
		const result = await requestCatalogFromBackground(port);
		expect(port.disconnected).toBe(true);
		expect(result.status).toBe("remote");
		if (result.status === "unavailable") return;
		expect(result.manifest).toEqual(catalog.manifest);
		expect("archive" in result).toBe(false);
		expect(Array.from(result.assets.get("emotes/wave.svg") ?? [])).toEqual([
			1, 2, 3,
		]);
		expect(port.sent[0]).toEqual({ type: "catalog:load" });
		const ackCount = port.sent.filter(
			(message) =>
				typeof message === "object" &&
				message !== null &&
				"type" in message &&
				message.type === "catalog:ack",
		).length;
		expect(ackCount).toBe(5);
	});

	it("resolves unavailable when the port disconnects or sends garbage", async () => {
		const disconnected = new FakePort(() => [], false);
		const pending = requestCatalogFromBackground(disconnected);
		disconnected.close();
		const result = await pending;
		expect(result.status).toBe("unavailable");
		expect(portUnavailable(result)).toMatch(/connection closed/);

		const malformed = new FakePort(() => [
			{
				type: "catalog:chunk",
				path: "emotes/wave.svg",
				offset: 0,
				data: "AA==",
			},
		]);
		const malformedResult = await requestCatalogFromBackground(malformed);
		expect(malformedResult.status).toBe("unavailable");
		expect(portUnavailable(malformedResult)).toMatch(/before catalog start/);
	});

	it("times out when the background stops sending messages", async () => {
		const silent = new FakePort(() => [], false);
		const result = await requestCatalogFromBackground(silent, 20);
		expect(result.status).toBe("unavailable");
		expect(portUnavailable(result)).toMatch(/timed out/);
		expect(silent.disconnected).toBe(true);
	});
});

function portUnavailable(
	result: Awaited<ReturnType<typeof requestCatalogFromBackground>>,
): string {
	return result.status === "unavailable" ? result.message : "";
}
