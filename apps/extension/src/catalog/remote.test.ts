import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import { describe, expect, it } from "vitest";
import { fetchRemoteArchive, type CatalogFetchResponse } from "./remote";
import { CATALOG_TIMEOUT_MS } from "../config";

const VERSION_HEADER = CATALOG_TRANSPORT.versionHeader;
const VERSION = String(CATALOG_TRANSPORT.version);

function catalogHeaders(
	status: number,
	headers: Record<string, string> = {},
): Record<string, string> {
	const defaults: Record<string, string> = {};
	if (status === 200) {
		defaults["content-type"] = CATALOG_TRANSPORT.mediaType;
	}
	if (status === 200 || status === 304) {
		defaults[VERSION_HEADER] = VERSION;
	}
	const normalized: Record<string, string> = {};
	for (const [key, value] of Object.entries({ ...defaults, ...headers })) {
		normalized[key.toLowerCase()] = value;
	}
	return normalized;
}

function response(
	status: number,
	body: Uint8Array,
	headers: Record<string, string> = {},
	bodyStream?: ReadableStream<Uint8Array>,
): CatalogFetchResponse {
	const allHeaders = catalogHeaders(status, headers);
	return {
		status,
		ok: status >= 200 && status < 300,
		headers: { get: (name) => allHeaders[name.toLowerCase()] ?? null },
		body: bodyStream,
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
		expect(remote.kind).toBe("modified");
		if (remote.kind !== "modified") return;
		expect(remote.etag).toBe('"next"');
		expect(Array.from(remote.archive)).toEqual([7, 8]);
	});

	it("accepts media type parameters", async () => {
		const remote = await fetchRemoteArchive({
			url: "https://example.test/archive",
			etag: null,
			fetch: async () =>
				response(200, new Uint8Array([1]), {
					"content-type": `${CATALOG_TRANSPORT.mediaType}; charset=binary`,
				}),
		});
		expect(remote.kind).toBe("modified");
		if (remote.kind !== "modified") return;
		expect(Array.from(remote.archive)).toEqual([1]);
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
			kind: "not-modified",
			etag: '"abc"',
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

	it("rejects a missing or wrong transport version", async () => {
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: null,
				fetch: async () =>
					response(200, new Uint8Array([1]), { [VERSION_HEADER]: "" }),
			}),
		).rejects.toThrow(/transport version/);
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: '"abc"',
				fetch: async () =>
					response(304, new Uint8Array(), { [VERSION_HEADER]: "2" }),
			}),
		).rejects.toThrow(/transport version/);
	});

	it("rejects a missing or wrong media type", async () => {
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: null,
				fetch: async () =>
					response(200, new Uint8Array([1]), {
						"content-type": "application/json",
					}),
			}),
		).rejects.toThrow(/media type/);
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: null,
				fetch: async () =>
					response(200, new Uint8Array([1]), { "content-type": "" }),
			}),
		).rejects.toThrow(/media type/);
	});

	it("rejects bodies above the archive limit before full allocation", async () => {
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: null,
				maxArchiveBytes: 4,
				fetch: async () =>
					response(200, new Uint8Array([1]), { "content-length": "5" }),
			}),
		).rejects.toThrow(/exceeds 4 bytes/);

		const stream = new ReadableStream<Uint8Array>({
			start(controller) {
				controller.enqueue(new Uint8Array([1, 2, 3]));
				controller.enqueue(new Uint8Array([4, 5, 6]));
				controller.close();
			},
		});
		await expect(
			fetchRemoteArchive({
				url: "https://example.test/archive",
				etag: null,
				maxArchiveBytes: 4,
				fetch: async () => response(200, new Uint8Array([1]), {}, stream),
			}),
		).rejects.toThrow(/exceeds 4 bytes/);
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

	it("reports an external cancellation separately from timeout", async () => {
		const controller = new AbortController();
		const fetch = (_url: string, init: RequestInit) =>
			new Promise<CatalogFetchResponse>((_resolve, reject) => {
				init.signal?.addEventListener("abort", () => {
					reject(new Error("aborted"));
				});
			});
		const pending = fetchRemoteArchive({
			url: "https://example.test/archive",
			etag: null,
			signal: controller.signal,
			fetch,
		});
		controller.abort();
		await expect(pending).rejects.toThrow(/canceled/);
	});
});
