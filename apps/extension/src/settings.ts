import {
	DEFAULT_CATALOG_URL,
	DEFAULT_HOST_PERMISSION,
	TWITCH_HOST_PERMISSION,
} from "./config";

export interface CatalogIdentity {
	url: string;
	hostPermission: string;
	cacheKey: string;
}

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

export function catalogIdentity(url: string): CatalogIdentity {
	const normalized = normalizeCatalogUrl(url);
	const parsed = new URL(normalized);
	const hostPermission = `${parsed.protocol}//${parsed.hostname}/*`;
	return {
		url: normalized,
		hostPermission,
		cacheKey: normalized,
	};
}

export function catalogHostPermission(url: string): string {
	return catalogIdentity(url).hostPermission;
}

export function storedCatalogOverride(value: unknown): string | null {
	if (typeof value !== "string") return null;
	const trimmed = value.trim();
	return trimmed === "" ? null : trimmed;
}

export function resolveCatalogIdentity(storedValue: unknown): CatalogIdentity {
	const override = storedCatalogOverride(storedValue);
	try {
		return catalogIdentity(override ?? DEFAULT_CATALOG_URL);
	} catch {
		return catalogIdentity(DEFAULT_CATALOG_URL);
	}
}

export function resolveCatalogUrl(storedValue: unknown): string {
	return resolveCatalogIdentity(storedValue).url;
}

export function catalogPermissionToRevoke(previousUrl: unknown): string | null {
	const previous = storedCatalogOverride(previousUrl);
	if (previous === null) {
		return null;
	}
	let permission: string;
	try {
		permission = catalogHostPermission(previous);
	} catch {
		return null;
	}
	if (
		permission === DEFAULT_HOST_PERMISSION ||
		permission === TWITCH_HOST_PERMISSION
	) {
		return null;
	}
	return permission;
}
