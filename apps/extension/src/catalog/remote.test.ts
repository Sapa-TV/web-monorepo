import { describe, expect, it } from "vitest";
import { fetchRemoteArchive, type CatalogFetchResponse } from "./remote";
import { CATALOG_TIMEOUT_MS } from "../config";

function response(
	status: number,
	body: Uint8Array,
	headers: Record<string, string> = {},
): CatalogFetchResponse {
	return {
		status,
		ok: status >= 200 && status < 300,
		headers: { get: (name) => headers[name.toLowerCase()] ?? null },
		arrayBuffer: async () =>
			body.buffer.slice(
				body.byteOffset,
				body.byteOffset + body.byteLength,
			) as ArrayBuffer,
	};
}

describe("fetchRemoteArchive", () => {
	it("uses the default timeout", () => {
		expect(CATALOG_TIMEOUT_MS).toBe(3000);
	});

	it("sends conditional headers and returns archive and ETag", async () => {
		let seenUrl = "";
		let seenInit: RequestInit | undefined;
		const remote = await fetchRemoteArchive({
			url: "https://sapa-tv.ru/api/catalog/archive",
			etag: '"abc"',
			fetch: async (url, init) => {
				seenUrl = url;
				seenInit = init;
				return response(200, new Uint8Array([7, 8]), { etag: '"next"' });
			},
		});
		expect(seenUrl).toBe("https://sapa-tv.ru/api/catalog/archive");
		expect(seenInit?.credentials).toBe("omit");
		expect(seenInit?.headers).toEqual({ "If-None-Match": '"abc"' });
		expect(remote.notModified).toBe(false);
		expect(remote.etag).toBe('"next"');
		expect(Array.from(remote.archive ?? [])).toEqual([7, 8]);
	});

	it("handles 304 without a body", async () => {
		let seenInit: RequestInit | undefined;
		const remote = await fetchRemoteArchive({
			url: "https://example.test/archive",
			etag: '"abc"',
			fetch: async (_url, init) => {
				seenInit = init;
				return response(304, new Uint8Array());
			},
		});
		expect(seenInit?.headers).toEqual({ "If-None-Match": '"abc"' });
		expect(remote).toEqual({
			archive: null,
			etag: '"abc"',
			notModified: true,
		});
	});

	it("omits If-None-Match without an ETag", async () => {
		let seenInit: RequestInit | undefined;
		await fetchRemoteArchive({
			url: "https://example.test/archive",
			etag: null,
			fetch: async (_url, init) => {
				seenInit = init;
				return response(200, new Uint8Array([1]));
			},
		});
		expect(seenInit?.headers).toEqual({});
	});

	it("rejects HTTP errors and invalid URLs", async () => {
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: null,
				fetch: async () => response(503, new Uint8Array()),
			}),
		).rejects.toThrow(/HTTP status 503/);

		await expect(
			fetchRemoteArchive({
				url: "/relative/archive",
				etag: null,
				fetch: async () => response(200, new Uint8Array()),
			}),
		).rejects.toThrow(/absolute URL/);

		await expect(
			fetchRemoteArchive({
				url: "ftp://example.test/archive",
				etag: null,
				fetch: async () => response(200, new Uint8Array()),
			}),
		).rejects.toThrow(/http or https/);
	});

	it("aborts the request after the timeout", async () => {
		const fetch = (_url: string, init: RequestInit) =>
			new Promise<CatalogFetchResponse>((_resolve, reject) => {
				init.signal?.addEventListener("abort", () => {
					reject(new Error("aborted"));
				});
			});
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: null,
				timeoutMs: 20,
				fetch,
			}),
		).rejects.toThrow(/timed out after 20 ms/);
	});
});
