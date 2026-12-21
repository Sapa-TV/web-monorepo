import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import { describe, expect, it } from "vitest";
import type { CachedCatalog, CatalogCache } from "./cache";
import { archiveFor, baseManifest } from "./fixtures";
import type { CatalogFetch, CatalogFetchResponse } from "./remote";
import { CatalogSource } from "./source";

class MemoryCache implements CatalogCache {
	values = new Map<string, CachedCatalog>();
	deleted: string[] = [];

	async get(key: string): Promise<CachedCatalog | null> {
		return this.values.get(key) ?? null;
	}

	async set(key: string, value: CachedCatalog): Promise<void> {
		this.values.set(key, value);
	}

	async delete(key: string): Promise<void> {
		this.deleted.push(key);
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
	const all: Record<string, string> = {};
	for (const [key, value] of Object.entries({ ...defaults, ...headers })) {
		all[key.toLowerCase()] = value;
	}
	return {
		status,
		ok: status >= 200 && status < 300,
		headers: { get: (name) => all[name.toLowerCase()] ?? null },
		arrayBuffer: async () =>
			body.buffer.slice(
				body.byteOffset,
				body.byteOffset + body.byteLength,
			) as ArrayBuffer,
	};
}

function sourceWith(
	stored: { value: unknown },
	cache: CatalogCache,
	fetch: CatalogFetch,
) {
	return new CatalogSource({
		getStoredUrl: async () => stored.value,
		cache,
		fetch,
		fetchLocal: async () => null,
		warn: () => {},
	});
}

describe("CatalogSource", () => {
	it("deduplicates concurrent loads for the same catalog URL", async () => {
		const stored = { value: "https://a.test/archive" };
		const cache = new MemoryCache();
		let resolveFetch: ((response: CatalogFetchResponse) => void) | undefined;
		let fetchCalls = 0;
		const source = sourceWith(stored, cache, (_url, init) => {
			fetchCalls += 1;
			return new Promise<CatalogFetchResponse>((resolve, reject) => {
				init.signal?.addEventListener("abort", () =>
					reject(new Error("aborted")),
				);
				resolveFetch = resolve;
			});
		});
		const first = source.load();
		const second = source.load();
		await Promise.resolve();
		await Promise.resolve();
		expect(fetchCalls).toBe(1);
		resolveFetch?.(response(200, archiveFor(baseManifest()), { etag: '"a"' }));
		const [a, b] = await Promise.all([first, second]);
		expect(a.status).toBe("remote");
		expect(b.status).toBe("remote");
		expect(fetchCalls).toBe(1);
	});

	it("cancels the old in-flight load and deletes the old cache on URL change", async () => {
		const stored = { value: "https://old.test/archive" };
		const cache = new MemoryCache();
		cache.values.set("https://old.test/archive", {
			archive: archiveFor(baseManifest()),
			etag: '"old"',
		});
		const urls: string[] = [];
		const fetch: CatalogFetch = (url, init) => {
			urls.push(url);
			if (url.startsWith("https://old.test")) {
				return new Promise<CatalogFetchResponse>((_resolve, reject) => {
					init.signal?.addEventListener("abort", () =>
						reject(new Error("aborted")),
					);
				});
			}
			return Promise.resolve(
				response(200, archiveFor(baseManifest()), { etag: '"new"' }),
			);
		};
		const source = sourceWith(stored, cache, fetch);
		const oldLoad = source.load();
		await Promise.resolve();
		await Promise.resolve();
		await source.handleUrlChange(
			"https://old.test/archive",
			"https://new.test/archive",
		);
		await expect(oldLoad).rejects.toThrow(/canceled/);
		expect(cache.deleted).toEqual(["https://old.test/archive"]);
		expect(cache.values.has("https://old.test/archive")).toBe(false);

		stored.value = "https://new.test/archive";
		const newResult = await source.load();
		expect(newResult.status).toBe("remote");
		expect(urls).toContain("https://new.test/archive");
	});

	it("keeps the same in-flight load when the URL does not change", async () => {
		const stored = { value: "https://a.test/archive" };
		const cache = new MemoryCache();
		let resolveFetch: ((response: CatalogFetchResponse) => void) | undefined;
		const source = sourceWith(
			stored,
			cache,
			() =>
				new Promise<CatalogFetchResponse>((resolve, reject) => {
					resolveFetch = resolve;
					setTimeout(() => reject(new Error("not resolved")), 0);
				}),
		);
		const pending = source.load();
		await Promise.resolve();
		await Promise.resolve();
		await source.handleUrlChange(
			"https://a.test/archive",
			"https://a.test/archive",
		);
		expect(cache.deleted).toEqual([]);
		resolveFetch?.(response(200, archiveFor(baseManifest())));
		expect((await pending).status).toBe("remote");
	});
});
