import { describe, expect, it } from "vitest";
import manifest from "../manifest.config";
import {
	CATALOG_TIMEOUT_MS,
	DEFAULT_CATALOG_URL,
	DEFAULT_HOST_PERMISSION,
	TWITCH_HOST_PERMISSION,
} from "./config";
import {
	catalogHostPermission,
	catalogPermissionToRevoke,
	normalizeCatalogUrl,
	resolveCatalogUrl,
	storedCatalogOverride,
} from "./settings";
import { parseCachedCatalogRecord } from "./catalog/cache";
import { createContentCatalog } from "./content/catalog-state";

describe("settings", () => {
	it("normalizes URLs and keeps the default host permission in sync", () => {
		expect(normalizeCatalogUrl(" https://example.com/archive#section ")).toBe(
			"https://example.com/archive",
		);
		expect(() => normalizeCatalogUrl("relative/path")).toThrow(/absolute/);
		expect(() => normalizeCatalogUrl("ftp://example.com/archive")).toThrow(
			/http or https/,
		);
		expect(DEFAULT_HOST_PERMISSION).toBe(
			catalogHostPermission(DEFAULT_CATALOG_URL),
		);
		expect(CATALOG_TIMEOUT_MS).toBe(3000);
	});

	it("resolves stored overrides", () => {
		expect(storedCatalogOverride("  ")).toBeNull();
		expect(storedCatalogOverride(42)).toBeNull();
		expect(storedCatalogOverride(" https://override.example/a ")).toBe(
			"https://override.example/a",
		);
		expect(resolveCatalogUrl(undefined)).toBe(DEFAULT_CATALOG_URL);
		expect(resolveCatalogUrl("https://override.example/a")).toBe(
			"https://override.example/a",
		);
	});

	it("builds host match patterns without ports", () => {
		expect(catalogHostPermission("http://localhost:3000/api/catalog")).toBe(
			"http://localhost/*",
		);
	});

	it("revokes only custom override host permissions", () => {
		expect(catalogPermissionToRevoke(null)).toBeNull();
		expect(catalogPermissionToRevoke("not a url")).toBeNull();
		expect(catalogPermissionToRevoke(DEFAULT_CATALOG_URL)).toBeNull();
		expect(catalogPermissionToRevoke(TWITCH_HOST_PERMISSION)).toBeNull();
		expect(catalogPermissionToRevoke("https://override.example/archive")).toBe(
			"https://override.example/*",
		);
	});
});

describe("manifest", () => {
	it("derives host permissions from config and does not pin an extension key", () => {
		const record = manifest as unknown as Record<string, unknown>;
		expect(record.host_permissions).toContain(DEFAULT_HOST_PERMISSION);
		expect(record.host_permissions).toContain(TWITCH_HOST_PERMISSION);
		expect(record.optional_host_permissions).toEqual([
			"https://*/*",
			"http://*/*",
		]);
		expect("key" in record).toBe(false);
	});
});

describe("catalog cache record", () => {
	it("parses stored records and rejects invalid values", () => {
		const bytes = new Uint8Array([1, 2, 3]);
		expect(parseCachedCatalogRecord({ archive: bytes, etag: '"a"' })).toEqual({
			archive: bytes,
			etag: '"a"',
		});
		expect(
			parseCachedCatalogRecord({
				archive: bytes.slice().buffer,
				etag: null,
			}),
		).toEqual({ archive: bytes, etag: null });
		expect(parseCachedCatalogRecord({ archive: "bad" })).toBeNull();
		expect(parseCachedCatalogRecord(null)).toBeNull();
	});
});

describe("content catalog", () => {
	it("creates object URLs for delivered assets", () => {
		const manifestData = {
			version: "1",
			emotes: [
				{
					code: "Wave",
					path: "emotes/wave.svg",
					format: "svg" as const,
					animated: false,
					source: "test",
				},
			],
		};
		const catalog = createContentCatalog(
			{
				status: "cached",
				etag: '"e"',
				manifest: manifestData,
				assets: new Map([["emotes/wave.svg", new Uint8Array([1])]]),
				archive: new Uint8Array([1]),
			},
			() => "blob:test",
		);
		expect(catalog.status).toBe("cached");
		expect(catalog.assets.get("emotes/wave.svg")).toEqual({
			bytes: new Uint8Array([1]),
			url: "blob:test",
		});
	});
});
