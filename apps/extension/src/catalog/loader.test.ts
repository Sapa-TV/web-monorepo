import { describe, expect, it } from "vitest";
import { CATALOG_TIMEOUT_MS } from "../config";
import { archiveFor, baseManifest } from "./fixtures";
import { loadCatalog, type CatalogLoadResult } from "./loader";
import type { CachedCatalog, CatalogCache } from "./cache";
import type { CatalogFetch, CatalogFetchResponse } from "./remote";
import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";

class MemoryCache implements CatalogCache {
	values = new Map<string, CachedCatalog>();
	failRead = false;
	failWrite = false;
	deletedKeys: string[] = [];

	async get(key: string): Promise<CachedCatalog | null> {
		if (this.failRead) throw new Error("cache read broken");
		return this.values.get(key) ?? null;
	}

	async set(key: string, value: CachedCatalog): Promise<void> {
		if (this.failWrite) throw new Error("cache write broken");
		this.values.set(key, value);
	}

	async delete(key: string): Promise<void> {
		this.deletedKeys.push(key);
		this.values.delete(key);
	}
}

function response(
	status: number,
	body: Uint8Array,
	headers: Record<string, string> = {},
): CatalogFetchResponse {
	const defaults: Record<string, string> = {
		[CATALOG_TRANSPORT.versionHeader]: String(CATALOG_TRANSPORT.version),
	};
	if (status === 200) {
		defaults["content-type"] = CATALOG_TRANSPORT.mediaType;
	}
	const allHeaders: Record<string, string> = {};
	for (const [key, value] of Object.entries({ ...defaults, ...headers })) {
		allHeaders[key.toLowerCase()] = value;
	}
	return {
		status,
		ok: status >= 200 && status < 300,
		headers: { get: (name) => allHeaders[name.toLowerCase()] ?? null },
		arrayBuffer: async () =>
			body.buffer.slice(
				body.byteOffset,
				body.byteOffset + body.byteLength,
			) as ArrayBuffer,
	};
}

function remoteFetch(
	archive: Uint8Array,
	etag = '"etag-1"',
): { fetch: CatalogFetch; calls: Array<{ url: string; init: RequestInit }> } {
	const calls: Array<{ url: string; init: RequestInit }> = [];
	return {
		calls,
		fetch: async (url, init) => {
			calls.push({ url, init });
			return response(200, archive, { etag });
		},
	};
}

describe("loadCatalog", () => {
	it("loads, decodes and caches the remote archive by normalized URL", async () => {
		const manifest = baseManifest();
		const archive = archiveFor(manifest);
		const remote = remoteFetch(archive);
		const cache = new MemoryCache();
		const result = await loadCatalog({
			catalogUrl: "https://example.test/archive",
			fetch: remote.fetch,
			cache,
			fetchLocal: async () => null,
			warn: () => {},
		});
		expect(result.status).toBe("remote");
		if (result.status !== "remote") return;
		expect(result.manifest).toEqual(manifest);
		expect(result.etag).toBe('"etag-1"');
		const cached = cache.values.get("https://example.test/archive");
		expect(cached?.etag).toBe('"etag-1"');
		expect(Array.from(cached?.archive ?? [])).toEqual(Array.from(archive));
	});

	it("revalidates with ETag and uses the cached archive on 304", async () => {
		const manifest = baseManifest();
		const archive = archiveFor(manifest);
		const cache = new MemoryCache();
		const key = "https://example.test/archive";
		cache.values.set(key, { archive, etag: '"cached-etag"' });
		const calls: RequestInit[] = [];
		const result = await loadCatalog({
			catalogUrl: key,
			fetch: async (_url, init) => {
				calls.push(init);
				return response(304, new Uint8Array());
			},
			cache,
			fetchLocal: async () => null,
			warn: () => {},
		});
		expect(result.status).toBe("cached");
		expect(calls[0]?.headers).toEqual({
			"If-None-Match": '"cached-etag"',
		});
		if (result.status === "cached") {
			expect(result.manifest).toEqual(manifest);
		}
	});

	it("does not reuse another catalog URL's cached ETag or archive", async () => {
		const manifest = baseManifest();
		const cache = new MemoryCache();
		cache.values.set("https://old.example/archive", {
			archive: archiveFor(manifest),
			etag: '"old"',
		});
		const seenEtagHeaders: unknown[] = [];
		const result = await loadCatalog({
			catalogUrl: "https://new.example/archive",
			fetch: async (_url, init) => {
				seenEtagHeaders.push((init.headers as Record<string, string>) ?? {});
				return response(503, new Uint8Array());
			},
			cache,
			fetchLocal: async () => null,
			warn: () => {},
		});
		expect(seenEtagHeaders).toEqual([{}]);
		expect(result.status).toBe("unavailable");
	});

	it("falls back to the cached archive when remote fails or is invalid", async () => {
		const manifest = baseManifest();
		const cache = new MemoryCache();
		const key = "https://example.test/archive";
		cache.values.set(key, { archive: archiveFor(manifest), etag: '"cached"' });

		for (const fetch of [
			async () => response(503, new Uint8Array()),
			async () => response(200, new Uint8Array([1, 2, 3])),
			async () => response(200, new Uint8Array()),
		]) {
			const result: CatalogLoadResult = await loadCatalog({
				catalogUrl: key,
				fetch,
				cache,
				fetchLocal: async () => null,
				warn: () => {},
			});
			expect(result.status).toBe("cached");
		}
	});

	it("falls back through cached, local and unavailable in order", async () => {
		const manifest = baseManifest();
		const localArchive = archiveFor(manifest);

		const localResult = await loadCatalog({
			catalogUrl: "https://example.test/archive",
			fetch: async () => {
				throw new Error("offline");
			},
			cache: new MemoryCache(),
			fetchLocal: async () => localArchive,
			warn: () => {},
		});
		expect(localResult.status).toBe("local");
		if (localResult.status === "local") {
			expect(localResult.manifest).toEqual(manifest);
			expect(localResult.etag).toBeNull();
		}

		const unavailable = await loadCatalog({
			catalogUrl: "https://example.test/archive",
			fetch: async () => {
				throw new Error("offline");
			},
			cache: new MemoryCache(),
			fetchLocal: async () => null,
			warn: () => {},
		});
		expect(unavailable.status).toBe("unavailable");

		const brokenCache = new MemoryCache();
		brokenCache.values.set("https://example.test/archive", {
			archive: new Uint8Array([1, 2, 3]),
			etag: '"broken"',
		});
		const brokenLocal = await loadCatalog({
			catalogUrl: "https://example.test/archive",
			fetch: async () => {
				throw new Error("offline");
			},
			cache: brokenCache,
			fetchLocal: async () => {
				throw new Error("local broken");
			},
			warn: () => {},
		});
		expect(brokenLocal.status).toBe("unavailable");
	});

	it("uses the override URL and falls back when the remote times out", async () => {
		const manifest = baseManifest();
		const archive = archiveFor(manifest);
		const cache = new MemoryCache();
		const seenUrls: string[] = [];
		const timedOut = await loadCatalog({
			catalogUrl: "https://override.example/custom/archive.zip",
			fetch: async (url, init) => {
				seenUrls.push(url);
				return new Promise<CatalogFetchResponse>((_resolve, reject) => {
					init.signal?.addEventListener("abort", () => {
						reject(new Error("aborted"));
					});
				});
			},
			cache,
			fetchLocal: async () => archive,
			timeoutMs: 10,
			warn: () => {},
		});
		expect(seenUrls).toEqual(["https://override.example/custom/archive.zip"]);
		expect(timedOut.status).toBe("local");
	});

	it("stops loading without fallback when cancelled", async () => {
		const controller = new AbortController();
		const cache = new MemoryCache();
		const pending = loadCatalog({
			catalogUrl: "https://example.test/archive",
			fetch: async (_url, init) => {
				return new Promise<CatalogFetchResponse>((_resolve, reject) => {
					init.signal?.addEventListener("abort", () => {
						reject(new Error("aborted"));
					});
				});
			},
			cache,
			fetchLocal: async () => archiveFor(baseManifest()),
			signal: controller.signal,
			warn: () => {},
		});
		controller.abort();
		await expect(pending).rejects.toThrow(/canceled/);
		expect(cache.values.size).toBe(0);
	});

	it("keeps remote delivery when cache reads or writes fail", async () => {
		const manifest = baseManifest();
		const archive = archiveFor(manifest);
		const cache = new MemoryCache();
		cache.failRead = true;
		cache.failWrite = true;
		const result: CatalogLoadResult = await loadCatalog({
			catalogUrl: "https://example.test/archive",
			fetch: remoteFetch(archive).fetch,
			cache,
			fetchLocal: async () => null,
			warn: () => {},
		});
		expect(result.status).toBe("remote");
	});

	it("rejects 304 without a cached archive", async () => {
		const result = await loadCatalog({
			catalogUrl: "https://example.test/archive",
			fetch: async () => response(304, new Uint8Array()),
			cache: new MemoryCache(),
			fetchLocal: async () => null,
			warn: () => {},
		});
		expect(result.status).toBe("unavailable");
	});

	it("keeps the timeout default", () => {
		expect(CATALOG_TIMEOUT_MS).toBe(3000);
	});
});
