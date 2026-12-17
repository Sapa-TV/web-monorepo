import { DEFAULT_CATALOG_URL } from "./config";

export function normalizeCatalogUrl(input: string): string {
	const trimmed = input.trim();
	let url: URL;
	try {
		url = new URL(trimmed);
	} catch {
		throw new Error("Catalog URL must be an absolute URL.");
	}
	if (url.protocol !== "https:" && url.protocol !== "http:") {
		throw new Error("Catalog URL must use http or https.");
	}
	url.hash = "";
	return url.toString();
}

export function catalogHostPermission(url: string): string {
	const parsed = new URL(normalizeCatalogUrl(url));
	return `${parsed.protocol}//${parsed.hostname}/*`;
}

export function storedCatalogOverride(value: unknown): string | null {
	if (typeof value !== "string") return null;
	const trimmed = value.trim();
	return trimmed === "" ? null : trimmed;
}

export function resolveCatalogUrl(storedValue: unknown): string {
	return storedCatalogOverride(storedValue) ?? DEFAULT_CATALOG_URL;
}
