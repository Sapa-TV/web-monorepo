import { CATALOG_URL_STORAGE_KEY, DEFAULT_CATALOG_URL } from "../config";
import { IndexedDbCatalogCache } from "../catalog/cache";
import {
	catalogHostPermission,
	catalogIdentity,
	catalogPermissionToRevoke,
	normalizeCatalogUrl,
	resolveCatalogIdentity,
	resolveCatalogUrl,
	storedCatalogOverride,
} from "../settings";

const catalogCache = new IndexedDbCatalogCache();

function requireElement<T extends Element>(
	selector: string,
	constructor: { new (): T },
): T {
	const element = document.querySelector(selector);
	if (!(element instanceof constructor)) {
		throw new Error(`Options page element is missing: ${selector}`);
	}
	return element;
}

const form = requireElement("#catalog-form", HTMLFormElement);
const input = requireElement("#catalog-url", HTMLInputElement);
const resetButton = requireElement("#reset-catalog-url", HTMLButtonElement);
const status = requireElement("#status", HTMLParagraphElement);
let activeOverride: string | null = null;

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

async function removePermission(permission: string | null): Promise<boolean> {
	if (permission === null) {
		return true;
	}
	try {
		return await chrome.permissions.remove({ origins: [permission] });
	} catch {
		return false;
	}
}

async function deleteOldCache(cacheKey: string): Promise<boolean> {
	try {
		await catalogCache.delete(cacheKey);
		return true;
	} catch {
		return false;
	}
}

async function refreshFromStorage(): Promise<void> {
	const stored = await chrome.storage.local.get(CATALOG_URL_STORAGE_KEY);
	const override = storedCatalogOverride(stored[CATALOG_URL_STORAGE_KEY]);
	activeOverride = override;
	input.placeholder = DEFAULT_CATALOG_URL;
	input.value = override ?? "";
	status.textContent =
		override === null
			? "Using the default catalog URL."
			: "A custom catalog URL is active.";
}

async function clearCatalogUrl(): Promise<void> {
	const previousPermission = catalogPermissionToRevoke(activeOverride);
	const previousIdentity = resolveCatalogIdentity(activeOverride);
	await chrome.storage.local.remove(CATALOG_URL_STORAGE_KEY);
	activeOverride = null;
	input.value = "";
	const revoked = await removePermission(previousPermission);
	const cleared = await deleteOldCache(previousIdentity.cacheKey);
	const base = `Using the default catalog URL: ${resolveCatalogUrl(null)}`;
	status.textContent =
		revoked && cleared
			? base
			: `${base} ${revoked ? "" : "The previous host permission could not be removed. "}${cleared ? "" : "The previous cached catalog could not be removed."}`.trim();
}

async function saveCatalogUrl(): Promise<void> {
	const raw = input.value.trim();
	if (raw === "") {
		await clearCatalogUrl();
		return;
	}

	let normalized: string;
	try {
		normalized = normalizeCatalogUrl(raw);
	} catch (error) {
		status.textContent = errorMessage(error);
		return;
	}
	const nextIdentity = catalogIdentity(normalized);
	const permission = nextIdentity.hostPermission;
	let granted: boolean;
	try {
		granted = await chrome.permissions.request({ origins: [permission] });
	} catch (error) {
		status.textContent = `Host permission request failed: ${errorMessage(error)}`;
		return;
	}
	if (!granted) {
		status.textContent =
			"Host permission was not granted. The custom URL cannot be used.";
		return;
	}

	const previousPermission = catalogPermissionToRevoke(activeOverride);
	const previousIdentity = resolveCatalogIdentity(activeOverride);
	await chrome.storage.local.set({
		[CATALOG_URL_STORAGE_KEY]: normalized,
	});
	activeOverride = normalized;
	input.value = normalized;
	const revoked =
		previousPermission === permission
			? true
			: await removePermission(previousPermission);
	const cleared =
		previousIdentity.cacheKey === nextIdentity.cacheKey
			? true
			: await deleteOldCache(previousIdentity.cacheKey);
	const base = "Custom catalog URL saved.";
	const warnings = [
		revoked ? "" : "The previous host permission could not be removed.",
		cleared ? "" : "The previous cached catalog could not be removed.",
	].filter(Boolean);
	status.textContent =
		warnings.length === 0 ? base : `${base} ${warnings.join(" ")}`;
}

form.addEventListener("submit", (event) => {
	event.preventDefault();
	void saveCatalogUrl().catch((error: unknown) => {
		status.textContent = `Save failed: ${errorMessage(error)}`;
	});
});

resetButton.addEventListener("click", () => {
	void clearCatalogUrl().catch((error: unknown) => {
		status.textContent = `Reset failed: ${errorMessage(error)}`;
	});
});

void refreshFromStorage().catch((error: unknown) => {
	status.textContent = `Failed to read settings: ${errorMessage(error)}`;
});
