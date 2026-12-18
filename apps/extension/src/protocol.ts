import { CATALOG_CHUNK_SIZE } from "./config";
import { decodeCatalogArchive } from "./catalog/archive";
import type {
	AvailableCatalogStatus,
	CatalogLoadResult,
	LoadedCatalog,
} from "./catalog/loader";

export interface CatalogLoadMessage {
	type: "catalog:load";
}

export interface CatalogStartMessage {
	type: "catalog:start";
	status: AvailableCatalogStatus;
	etag: string | null;
	byteLength: number;
}

export interface CatalogChunkMessage {
	type: "catalog:chunk";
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
		byteLength: catalog.archive.length,
	};
}

export function* catalogChunkMessages(
	archive: Uint8Array,
	chunkSize = CATALOG_CHUNK_SIZE,
): Generator<CatalogChunkMessage> {
	if (!Number.isInteger(chunkSize) || chunkSize <= 0) {
		throw new Error("Catalog chunk size must be a positive integer.");
	}
	for (let offset = 0; offset < archive.length; offset += chunkSize) {
		yield {
			type: "catalog:chunk",
			data: encodeBase64(archive.subarray(offset, offset + chunkSize)),
		};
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
	if (
		typeof message.byteLength !== "number" ||
		!Number.isInteger(message.byteLength) ||
		message.byteLength < 0
	) {
		throw new Error("Catalog start message has an invalid byte length.");
	}
	if (message.etag !== null && typeof message.etag !== "string") {
		throw new Error("Catalog start message has an invalid ETag.");
	}
	return {
		type: "catalog:start",
		status: parseAvailableStatus(message.status),
		etag: message.etag,
		byteLength: message.byteLength,
	};
}

export class CatalogMessageCollector {
	private start: CatalogStartMessage | null = null;
	private chunks: Uint8Array[] = [];
	private received = 0;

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
			this.start = parseStartMessage(message);
			this.chunks = [];
			this.received = 0;
			return null;
		}

		if (message.type !== "catalog:chunk" && message.type !== "catalog:done") {
			throw new Error("Unknown catalog message type.");
		}

		if (this.start === null) {
			throw new Error("Catalog message arrived before catalog start.");
		}

		if (message.type === "catalog:chunk") {
			if (typeof message.data !== "string") {
				throw new Error("Catalog chunk message is malformed.");
			}
			const bytes = decodeBase64(message.data);
			if (this.received + bytes.length > this.start.byteLength) {
				throw new Error("Catalog archive size does not match.");
			}
			this.chunks.push(bytes);
			this.received += bytes.length;
			return null;
		}

		if (this.received !== this.start.byteLength) {
			throw new Error("Catalog archive size does not match.");
		}
		const archive = new Uint8Array(this.received);
		let offset = 0;
		for (const chunk of this.chunks) {
			archive.set(chunk, offset);
			offset += chunk.length;
		}
		const decoded = decodeCatalogArchive(archive);
		return {
			status: this.start.status,
			manifest: decoded.manifest,
			assets: decoded.assets,
			archive,
			etag: this.start.etag,
		};
	}
}
