import type { EmoteCatalogManifest } from "@sapa-tv-ru/catalog-contract";
import { CATALOG_CHUNK_SIZE } from "./config";
import type {
	AvailableCatalogStatus,
	CatalogLoadResult,
	LoadedCatalog,
} from "./catalog/loader";
import { validateManifest } from "./catalog/validation";

export interface CatalogLoadMessage {
	type: "catalog:load";
}

export interface CatalogStartMessage {
	type: "catalog:start";
	status: AvailableCatalogStatus;
	etag: string | null;
	manifest: EmoteCatalogManifest;
	assets: Array<{ path: string; size: number }>;
}

export interface CatalogChunkMessage {
	type: "catalog:chunk";
	path: string;
	index: number;
	data: string;
}

export interface CatalogDoneMessage {
	type: "catalog:done";
}

export interface CatalogUnavailableMessage {
	type: "catalog:unavailable";
	message: string;
}

export type CatalogOutboundMessage =
	| CatalogStartMessage
	| CatalogChunkMessage
	| CatalogDoneMessage
	| CatalogUnavailableMessage;

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isCatalogLoadMessage(
	value: unknown,
): value is CatalogLoadMessage {
	return isRecord(value) && value.type === "catalog:load";
}

export function encodeBase64(bytes: Uint8Array): string {
	let binary = "";
	for (let offset = 0; offset < bytes.length; offset += 0x8000) {
		let part = "";
		for (const byte of bytes.subarray(offset, offset + 0x8000)) {
			part += String.fromCharCode(byte);
		}
		binary += part;
	}
	return btoa(binary);
}

export function decodeBase64(value: string): Uint8Array {
	let binary: string;
	try {
		binary = atob(value);
	} catch {
		throw new Error("Catalog chunk is not valid base64.");
	}
	const bytes = new Uint8Array(binary.length);
	for (let index = 0; index < binary.length; index += 1) {
		bytes[index] = binary.charCodeAt(index);
	}
	return bytes;
}

export function catalogStartMessage(
	catalog: LoadedCatalog,
): CatalogStartMessage {
	return {
		type: "catalog:start",
		status: catalog.status,
		etag: catalog.etag,
		manifest: catalog.manifest,
		assets: Array.from(catalog.assets, ([path, bytes]) => ({
			path,
			size: bytes.length,
		})),
	};
}

export function* catalogChunkMessages(
	catalog: LoadedCatalog,
	chunkSize = CATALOG_CHUNK_SIZE,
): Generator<CatalogChunkMessage> {
	if (!Number.isInteger(chunkSize) || chunkSize <= 0) {
		throw new Error("Catalog chunk size must be a positive integer.");
	}
	for (const [path, bytes] of catalog.assets) {
		let index = 0;
		for (let offset = 0; offset < bytes.length; offset += chunkSize) {
			const chunk = bytes.subarray(offset, offset + chunkSize);
			yield {
				type: "catalog:chunk",
				path,
				index,
				data: encodeBase64(chunk),
			};
			index += 1;
		}
	}
}

function parseAvailableStatus(value: unknown): AvailableCatalogStatus {
	if (value === "remote" || value === "cached" || value === "local") {
		return value;
	}
	throw new Error("Catalog message has an invalid status.");
}

function parseStartMessage(
	message: Record<string, unknown>,
): CatalogStartMessage {
	if (!Array.isArray(message.assets)) {
		throw new Error("Catalog start message has no asset list.");
	}
	const seen = new Set<string>();
	const assets: Array<{ path: string; size: number }> = [];
	for (const asset of message.assets) {
		if (!isRecord(asset)) {
			throw new Error("Catalog asset descriptor must be an object.");
		}
		if (typeof asset.path !== "string" || asset.path === "") {
			throw new Error("Catalog asset path must be a non-empty string.");
		}
		if (
			typeof asset.size !== "number" ||
			!Number.isInteger(asset.size) ||
			asset.size < 0
		) {
			throw new Error("Catalog asset size must be a non-negative integer.");
		}
		if (seen.has(asset.path)) {
			throw new Error(`Catalog asset path is repeated: ${asset.path}.`);
		}
		seen.add(asset.path);
		assets.push({ path: asset.path, size: asset.size });
	}
	return {
		type: "catalog:start",
		status: parseAvailableStatus(message.status),
		etag: typeof message.etag === "string" ? message.etag : null,
		manifest: validateManifest(message.manifest),
		assets,
	};
}

export class CatalogMessageCollector {
	private start: CatalogStartMessage | null = null;
	private chunks = new Map<string, Uint8Array[]>();

	handle(message: unknown): CatalogLoadResult | null {
		if (!isRecord(message) || typeof message.type !== "string") {
			throw new Error("Catalog message is malformed.");
		}

		if (message.type === "catalog:unavailable") {
			return {
				status: "unavailable",
				message:
					typeof message.message === "string" && message.message !== ""
						? message.message
						: "Catalog unavailable.",
			};
		}

		if (message.type === "catalog:start") {
			if (this.start !== null) {
				throw new Error("Catalog stream started twice.");
			}
			const start = parseStartMessage(message);
			this.start = start;
			this.chunks = new Map(start.assets.map((asset) => [asset.path, []]));
			return null;
		}

		if (message.type !== "catalog:chunk" && message.type !== "catalog:done") {
			throw new Error("Unknown catalog message type.");
		}

		if (this.start === null) {
			throw new Error("Catalog message arrived before catalog start.");
		}

		if (message.type === "catalog:chunk") {
			if (
				typeof message.path !== "string" ||
				typeof message.index !== "number" ||
				!Number.isInteger(message.index) ||
				message.index < 0 ||
				typeof message.data !== "string"
			) {
				throw new Error("Catalog chunk message is malformed.");
			}
			const chunks = this.chunks.get(message.path);
			if (chunks === undefined) {
				throw new Error(`Catalog chunk has unknown path: ${message.path}.`);
			}
			if (message.index !== chunks.length) {
				throw new Error(
					`Catalog chunk index is out of order: ${message.path}.`,
				);
			}
			chunks.push(decodeBase64(message.data));
			return null;
		}

		if (message.type === "catalog:done") {
			const assets = new Map<string, Uint8Array>();
			for (const descriptor of this.start.assets) {
				const chunks = this.chunks.get(descriptor.path) ?? [];
				const total = chunks.reduce((sum, chunk) => sum + chunk.length, 0);
				if (total !== descriptor.size) {
					throw new Error(
						`Catalog asset size does not match for ${descriptor.path}.`,
					);
				}
				const bytes = new Uint8Array(total);
				let offset = 0;
				for (const chunk of chunks) {
					bytes.set(chunk, offset);
					offset += chunk.length;
				}
				assets.set(descriptor.path, bytes);
			}
			return {
				status: this.start.status,
				manifest: this.start.manifest,
				assets,
				etag: this.start.etag,
			};
		}

		throw new Error(`Unknown catalog message type: ${message.type}.`);
	}
}
