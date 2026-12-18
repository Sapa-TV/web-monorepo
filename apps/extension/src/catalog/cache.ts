import {
	CATALOG_CACHE_DB_NAME,
	CATALOG_CACHE_KEY,
	CATALOG_CACHE_STORE_NAME,
	CATALOG_CACHE_VERSION,
} from "../config";

export interface CachedCatalog {
	archive: Uint8Array;
	etag: string | null;
}

export interface CatalogCache {
	get(): Promise<CachedCatalog | null>;
	set(value: CachedCatalog): Promise<void>;
}

interface StoredCacheRecord {
	id: string;
	archive: ArrayBuffer | Uint8Array;
	etag: string | null;
}

export function parseCachedCatalogRecord(value: unknown): CachedCatalog | null {
	if (typeof value !== "object" || value === null) return null;
	const record = value as Partial<StoredCacheRecord>;
	if (record.archive instanceof Uint8Array) {
		return {
			archive: record.archive,
			etag: typeof record.etag === "string" ? record.etag : null,
		};
	}
	if (record.archive instanceof ArrayBuffer) {
		return {
			archive: new Uint8Array(record.archive),
			etag: typeof record.etag === "string" ? record.etag : null,
		};
	}
	return null;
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

export class IndexedDbCatalogCache implements CatalogCache {
	async get(): Promise<CachedCatalog | null> {
		const db = await openDatabase();
		try {
			const transaction = db.transaction(CATALOG_CACHE_STORE_NAME, "readonly");
			const result = await requestResult(
				transaction
					.objectStore(CATALOG_CACHE_STORE_NAME)
					.get(CATALOG_CACHE_KEY),
			);
			return parseCachedCatalogRecord(result);
		} finally {
			db.close();
		}
	}

	async set(value: CachedCatalog): Promise<void> {
		const db = await openDatabase();
		await new Promise<void>((resolve, reject) => {
			const transaction = db.transaction(CATALOG_CACHE_STORE_NAME, "readwrite");
			const record: StoredCacheRecord = {
				id: CATALOG_CACHE_KEY,
				archive: value.archive.slice().buffer,
				etag: value.etag,
			};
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
			try {
				transaction.objectStore(CATALOG_CACHE_STORE_NAME).put(record);
			} catch (error) {
				fail(error);
			}
		});
	}
}
