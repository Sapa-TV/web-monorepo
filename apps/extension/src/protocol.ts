import {
	CATALOG_TRANSPORT,
	CatalogValidationError,
	parseCatalogManifest,
} from "@sapa-tv-ru/catalog-contract";
import type { EmoteCatalogManifest } from "@sapa-tv-ru/catalog-contract";
import { CATALOG_CHUNK_SIZE, CATALOG_TRANSFER_TIMEOUT_MS } from "./config";
import type {
	AvailableCatalogStatus,
	LoadedCatalog,
	UnavailableCatalog,
} from "./catalog/loader";

export interface CatalogLoadMessage {
	type: "catalog:load";
}

export interface CatalogAssetMetadata {
	path: string;
	byteLength: number;
}

export interface CatalogStartMessage {
	type: "catalog:start";
	status: AvailableCatalogStatus;
	etag: string | null;
	manifest: EmoteCatalogManifest;
	assets: CatalogAssetMetadata[];
}

export interface CatalogChunkMessage {
	type: "catalog:chunk";
	path: string;
	offset: number;
	data: string;
}

export interface CatalogAckMessage {
	type: "catalog:ack";
	path: string;
	offset: number;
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

export type CatalogInboundMessage = CatalogLoadMessage | CatalogAckMessage;

export interface CatalogTransferPort {
	postMessage(message: unknown): void;
	onMessage: {
		addListener(listener: (message: unknown) => void): void;
		removeListener(listener: (message: unknown) => void): void;
	};
	onDisconnect: {
		addListener(listener: () => void): void;
		removeListener(listener: () => void): void;
	};
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isCatalogLoadMessage(
	value: unknown,
): value is CatalogLoadMessage {
	return isRecord(value) && value.type === "catalog:load";
}

export function isCatalogAckMessage(
	value: unknown,
): value is CatalogAckMessage {
	return (
		isRecord(value) &&
		value.type === "catalog:ack" &&
		typeof value.path === "string" &&
		typeof value.offset === "number" &&
		Number.isInteger(value.offset) &&
		value.offset >= 0
	);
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

export function manifestAssetPaths(manifest: EmoteCatalogManifest): string[] {
	const paths: string[] = [];
	for (const emote of manifest.emotes) {
		paths.push(emote.path);
		if (emote.poster !== undefined && emote.poster !== null) {
			paths.push(emote.poster);
		}
	}
	return paths;
}

export function catalogStartMessage(
	catalog: LoadedCatalog,
): CatalogStartMessage {
	const assets = manifestAssetPaths(catalog.manifest).map((path) => {
		const bytes = catalog.assets.get(path);
		if (bytes === undefined) {
			throw new Error(`Catalog asset is missing from the snapshot: ${path}.`);
		}
		return { path, byteLength: bytes.length };
	});
	return {
		type: "catalog:start",
		status: catalog.status,
		etag: catalog.etag,
		manifest: catalog.manifest,
		assets,
	};
}

export function* catalogAssetChunkMessages(
	path: string,
	bytes: Uint8Array,
	chunkSize = CATALOG_CHUNK_SIZE,
): Generator<CatalogChunkMessage> {
	if (!Number.isInteger(chunkSize) || chunkSize <= 0) {
		throw new Error("Catalog chunk size must be a positive integer.");
	}
	for (let offset = 0; offset < bytes.length; offset += chunkSize) {
		yield {
			type: "catalog:chunk",
			path,
			offset,
			data: encodeBase64(bytes.subarray(offset, offset + chunkSize)),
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
	if (message.etag !== null && typeof message.etag !== "string") {
		throw new Error("Catalog start message has an invalid ETag.");
	}
	const manifest = parseCatalogManifest(message.manifest);
	const expectedPaths = manifestAssetPaths(manifest);
	if (!Array.isArray(message.assets)) {
		throw new Error("Catalog start message has no asset list.");
	}
	if (message.assets.length !== expectedPaths.length) {
		throw new Error("Catalog start asset list does not match the manifest.");
	}
	let total = 0;
	const assets: CatalogAssetMetadata[] = [];
	for (const [index, raw] of message.assets.entries()) {
		if (!isRecord(raw)) {
			throw new Error("Catalog start asset metadata is malformed.");
		}
		const path = raw.path;
		const byteLength = raw.byteLength;
		if (path !== expectedPaths[index]) {
			throw new Error("Catalog start asset list does not match the manifest.");
		}
		if (
			typeof byteLength !== "number" ||
			!Number.isInteger(byteLength) ||
			byteLength < 0 ||
			byteLength > CATALOG_TRANSPORT.limits.maxAssetBytes
		) {
			throw new Error(`Catalog asset ${path} has an invalid byte length.`);
		}
		total += byteLength;
		if (total > CATALOG_TRANSPORT.limits.maxTotalUncompressedBytes) {
			throw new Error("Catalog assets exceed the uncompressed size limit.");
		}
		assets.push({ path, byteLength });
	}
	return {
		type: "catalog:start",
		status: parseAvailableStatus(message.status),
		etag: message.etag,
		manifest,
		assets,
	};
}

interface AssetProgress {
	byteLength: number;
	received: number;
	chunks: Uint8Array[];
}

export class CatalogMessageCollector {
	private start: CatalogStartMessage | null = null;
	private assets = new Map<string, AssetProgress>();
	private done = false;
	private readonly onAck: ((ack: CatalogAckMessage) => void) | undefined;

	constructor(onAck?: (ack: CatalogAckMessage) => void) {
		this.onAck = onAck;
	}

	handle(message: unknown): LoadedCatalog | UnavailableCatalog | null {
		if (!isRecord(message) || typeof message.type !== "string") {
			throw new Error("Catalog message is malformed.");
		}
		if (this.done) {
			throw new Error("Catalog stream already finished.");
		}

		if (message.type === "catalog:unavailable") {
			if (this.start !== null) {
				throw new Error("Catalog became unavailable after the stream started.");
			}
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
			this.assets = new Map(
				this.start.assets.map((asset) => [
					asset.path,
					{ byteLength: asset.byteLength, received: 0, chunks: [] },
				]),
			);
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
				typeof message.offset !== "number" ||
				!Number.isInteger(message.offset) ||
				message.offset < 0 ||
				typeof message.data !== "string"
			) {
				throw new Error("Catalog chunk message is malformed.");
			}
			const progress = this.assets.get(message.path);
			if (progress === undefined) {
				throw new Error(
					`Catalog chunk references an unknown asset: ${message.path}.`,
				);
			}
			if (message.offset !== progress.received) {
				throw new Error(`Catalog asset ${message.path} arrived out of order.`);
			}
			const bytes = decodeBase64(message.data);
			if (bytes.length === 0 || bytes.length > CATALOG_CHUNK_SIZE) {
				throw new Error(
					`Catalog asset ${message.path} has an invalid chunk size.`,
				);
			}
			if (progress.received + bytes.length > progress.byteLength) {
				throw new Error(
					`Catalog asset ${message.path} exceeds its byte length.`,
				);
			}
			progress.chunks.push(bytes);
			progress.received += bytes.length;
			this.onAck?.({
				type: "catalog:ack",
				path: message.path,
				offset: message.offset,
			});
			return null;
		}

		const assets = new Map<string, Uint8Array>();
		for (const [path, progress] of this.assets) {
			if (progress.received !== progress.byteLength) {
				throw new Error(`Catalog asset ${path} is incomplete.`);
			}
			const bytes = new Uint8Array(progress.byteLength);
			let offset = 0;
			for (const chunk of progress.chunks) {
				bytes.set(chunk, offset);
				offset += chunk.length;
			}
			assets.set(path, bytes);
		}
		this.done = true;
		return {
			status: this.start.status,
			manifest: this.start.manifest,
			assets,
			etag: this.start.etag,
		};
	}
}

export interface SendCatalogOptions {
	chunkSize?: number;
	timeoutMs?: number;
	signal?: AbortSignal;
}

export async function sendCatalogSnapshot(
	port: CatalogTransferPort,
	catalog: LoadedCatalog,
	options: SendCatalogOptions = {},
): Promise<void> {
	const chunkSize = options.chunkSize ?? CATALOG_CHUNK_SIZE;
	const timeoutMs = options.timeoutMs ?? CATALOG_TRANSFER_TIMEOUT_MS;
	const signal = options.signal;
	let pending: {
		path: string;
		offset: number;
		resolve: () => void;
		reject: (error: Error) => void;
		timer: ReturnType<typeof setTimeout>;
	} | null = null;
	let disconnected = false;

	const rejectPending = (error: Error): void => {
		if (pending === null) return;
		const current = pending;
		pending = null;
		clearTimeout(current.timer);
		current.reject(error);
	};
	const onMessage = (message: unknown): void => {
		if (!isCatalogAckMessage(message) || pending === null) return;
		if (message.path !== pending.path || message.offset !== pending.offset)
			return;
		const current = pending;
		pending = null;
		clearTimeout(current.timer);
		current.resolve();
	};
	const onDisconnect = (): void => {
		disconnected = true;
		rejectPending(new Error("Catalog transfer connection closed."));
	};
	const onAbort = (): void => {
		rejectPending(new Error("Catalog transfer was canceled."));
	};
	const throwIfStopped = (): void => {
		if (signal?.aborted) throw new Error("Catalog transfer was canceled.");
		if (disconnected) throw new Error("Catalog transfer connection closed.");
	};
	const post = (message: unknown): void => {
		throwIfStopped();
		try {
			port.postMessage(message);
		} catch {
			throw new Error("Catalog transfer connection closed.");
		}
	};

	port.onMessage.addListener(onMessage);
	port.onDisconnect.addListener(onDisconnect);
	if (signal?.aborted) onAbort();
	else signal?.addEventListener("abort", onAbort, { once: true });

	try {
		throwIfStopped();
		post(catalogStartMessage(catalog));
		for (const path of manifestAssetPaths(catalog.manifest)) {
			const bytes = catalog.assets.get(path);
			if (bytes === undefined) {
				throw new Error(`Catalog asset is missing from the snapshot: ${path}.`);
			}
			for (const chunk of catalogAssetChunkMessages(path, bytes, chunkSize)) {
				const ack = new Promise<void>((resolve, reject) => {
					const timer = setTimeout(() => {
						if (pending === null) return;
						pending = null;
						reject(
							new Error(
								`Catalog transfer timed out waiting for ${chunk.path} at byte ${chunk.offset}.`,
							),
						);
					}, timeoutMs);
					pending = {
						path: chunk.path,
						offset: chunk.offset,
						resolve,
						reject,
						timer,
					};
					if (disconnected) {
						rejectPending(new Error("Catalog transfer connection closed."));
					} else if (signal?.aborted) {
						rejectPending(new Error("Catalog transfer was canceled."));
					}
				});
				try {
					post(chunk);
				} catch (error) {
					rejectPending(
						error instanceof Error ? error : new Error(String(error)),
					);
				}
				await ack;
			}
		}
		post({ type: "catalog:done" } satisfies CatalogDoneMessage);
	} finally {
		port.onMessage.removeListener(onMessage);
		port.onDisconnect.removeListener(onDisconnect);
		signal?.removeEventListener("abort", onAbort);
		if (pending !== null) {
			const current = pending;
			pending = null;
			clearTimeout(current.timer);
			current.reject(new Error("Catalog transfer stopped."));
		}
	}
}

export function catalogUnavailableMessage(
	message: string,
): CatalogUnavailableMessage {
	return { type: "catalog:unavailable", message };
}

export { CatalogValidationError };
