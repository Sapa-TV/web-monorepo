import { describe, expect, it } from "vitest";
import {
	requestCatalogFromBackground,
	type CatalogPort,
} from "./catalog-client";
import { baseManifest, archiveFor } from "../catalog/fixtures";
import { decodeCatalogArchive } from "../catalog/archive";
import type { LoadedCatalog } from "../catalog/loader";
import {
	catalogChunkMessages,
	catalogStartMessage,
	type CatalogOutboundMessage,
} from "../protocol";

class FakePort implements CatalogPort {
	private messageListeners: Array<(message: unknown) => void> = [];
	private disconnectListeners: Array<() => void> = [];
	readonly sent: unknown[] = [];
	disconnected = false;
	private readonly response: (message: unknown) => CatalogOutboundMessage[];

	constructor(response: (message: unknown) => CatalogOutboundMessage[]) {
		this.response = response;
	}

	postMessage(message: unknown): void {
		this.sent.push(message);
		for (const reply of this.response(message)) {
			for (const listener of this.messageListeners) listener(reply);
		}
	}

	disconnect(): void {
		this.disconnected = true;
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

	close(): void {
		for (const listener of this.disconnectListeners) listener();
	}
}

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

describe("requestCatalogFromBackground", () => {
	it("reassembles a catalog stream from the background port", async () => {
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
			return [
				catalogStartMessage(catalog),
				...catalogChunkMessages(catalog.archive, 2),
				{ type: "catalog:done" },
			];
		});
		const result = await requestCatalogFromBackground(port);
		expect(port.sent).toEqual([{ type: "catalog:load" }]);
		expect(port.disconnected).toBe(true);
		expect(result.status).toBe("remote");
		if (result.status === "unavailable") return;
		expect(result.manifest).toEqual(catalog.manifest);
		expect(Array.from(result.assets.get("emotes/wave.svg") ?? [])).toEqual([
			1, 2, 3,
		]);
	});

	it("resolves unavailable when the port disconnects or sends garbage", async () => {
		const disconnected = new FakePort(() => {
			return [];
		});
		const pending = requestCatalogFromBackground(disconnected);
		disconnected.close();
		const result = await pending;
		expect(result.status).toBe("unavailable");
		expect(portUnavailable(result)).toMatch(/connection closed/);

		const malformed = new FakePort(() => [
			{ type: "catalog:chunk", data: "AA==" },
		]);
		const malformedResult = await requestCatalogFromBackground(malformed);
		expect(malformedResult.status).toBe("unavailable");
		expect(portUnavailable(malformedResult)).toMatch(/before catalog start/);
	});
});

function portUnavailable(
	result: Awaited<ReturnType<typeof requestCatalogFromBackground>>,
): string {
	return result.status === "unavailable" ? result.message : "";
}
