import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import {
	CATALOG_CACHE_DB_NAME,
	CATALOG_CACHE_STORE_NAME,
	CATALOG_CACHE_VERSION,
} from "../config";

export interface CachedCatalog {
	archive: Uint8Array;
	etag: string | null;
}

export interface CatalogCache {
	get(key: string): Promise<CachedCatalog | null>;
	set(key: string, value: CachedCatalog): Promise<void>;
	delete(key: string): Promise<void>;
}

interface StoredCacheRecord {
	id: string;
	archive: ArrayBuffer | Uint8Array;
	etag: string | null;
}

function validRecord(
	record: Partial<StoredCacheRecord>,
	expectedKey?: string,
): CachedCatalog | null {
	if (expectedKey !== undefined && record.id !== expectedKey) return null;
	const archive =
		record.archive instanceof Uint8Array
			? record.archive
			: record.archive instanceof ArrayBuffer
				? new Uint8Array(record.archive)
				: null;
	if (archive === null) return null;
	if (archive.length > CATALOG_TRANSPORT.limits.maxArchiveBytes) return null;
	return {
		archive,
		etag: typeof record.etag === "string" ? record.etag : null,
	};
}

export function parseCachedCatalogRecord(
	value: unknown,
	expectedKey?: string,
): CachedCatalog | null {
	if (typeof value !== "object" || value === null) return null;
	return validRecord(value as Partial<StoredCacheRecord>, expectedKey);
}

function requestResult<T>(request: IDBRequest<T>): Promise<T> {
	return new Promise<T>((resolve, reject) => {
		request.onsuccess = () => resolve(request.result);
		request.onerror = () =>
			reject(request.error ?? new Error("IndexedDB request failed."));
	});
}

function openDatabase(): Promise<IDBDatabase> {
	return new Promise<IDBDatabase>((resolve, reject) => {
		const request = indexedDB.open(
			CATALOG_CACHE_DB_NAME,
			CATALOG_CACHE_VERSION,
		);
		request.onupgradeneeded = () => {
			const db = request.result;
			if (!db.objectStoreNames.contains(CATALOG_CACHE_STORE_NAME)) {
				db.createObjectStore(CATALOG_CACHE_STORE_NAME, { keyPath: "id" });
			}
		};
		request.onsuccess = () => resolve(request.result);
		request.onerror = () =>
			reject(request.error ?? new Error("Failed to open catalog cache."));
		request.onblocked = () =>
			reject(new Error("Catalog cache database is blocked."));
	});
}

function completeTransaction(
	db: IDBDatabase,
	transaction: IDBTransaction,
): Promise<void> {
	return new Promise<void>((resolve, reject) => {
		const fail = (error: unknown): void => {
			db.close();
			reject(
				error instanceof Error
					? error
					: new Error("Catalog cache write failed."),
			);
		};
		transaction.oncomplete = () => {
			db.close();
			resolve();
		};
		transaction.onerror = () =>
			fail(transaction.error ?? new Error("Catalog cache write failed."));
		transaction.onabort = () =>
			fail(transaction.error ?? new Error("Catalog cache write aborted."));
	});
}

export class IndexedDbCatalogCache implements CatalogCache {
	async get(key: string): Promise<CachedCatalog | null> {
		const db = await openDatabase();
		try {
			const transaction = db.transaction(CATALOG_CACHE_STORE_NAME, "readonly");
			const result = await requestResult(
				transaction.objectStore(CATALOG_CACHE_STORE_NAME).get(key),
			);
			return parseCachedCatalogRecord(result, key);
		} finally {
			db.close();
		}
	}

	async set(key: string, value: CachedCatalog): Promise<void> {
		const db = await openDatabase();
		const transaction = db.transaction(CATALOG_CACHE_STORE_NAME, "readwrite");
		const done = completeTransaction(db, transaction);
		const record: StoredCacheRecord = {
			id: key,
			archive: value.archive.slice().buffer,
			etag: value.etag,
		};
		try {
			transaction.objectStore(CATALOG_CACHE_STORE_NAME).put(record);
		} catch (error) {
			db.close();
			throw error;
		}
		await done;
	}

	async delete(key: string): Promise<void> {
		const db = await openDatabase();
		const transaction = db.transaction(CATALOG_CACHE_STORE_NAME, "readwrite");
		const done = completeTransaction(db, transaction);
		try {
			transaction.objectStore(CATALOG_CACHE_STORE_NAME).delete(key);
		} catch (error) {
			db.close();
			throw error;
		}
		await done;
	}
}
