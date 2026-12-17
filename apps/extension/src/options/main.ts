import { CATALOG_URL_STORAGE_KEY, DEFAULT_CATALOG_URL } from "../config";
import {
	catalogHostPermission,
	normalizeCatalogUrl,
	resolveCatalogUrl,
	storedCatalogOverride,
} from "../settings";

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

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

async function refreshFromStorage(): Promise<void> {
	const stored = await chrome.storage.local.get(CATALOG_URL_STORAGE_KEY);
	const override = storedCatalogOverride(stored[CATALOG_URL_STORAGE_KEY]);
	input.placeholder = DEFAULT_CATALOG_URL;
	input.value = override ?? "";
	status.textContent =
		override === null
			? "Using the default catalog URL."
			: "A custom catalog URL is active.";
}

async function saveCatalogUrl(): Promise<void> {
	const raw = input.value.trim();
	if (raw === "") {
		await chrome.storage.local.remove(CATALOG_URL_STORAGE_KEY);
		input.value = "";
		status.textContent = "Using the default catalog URL.";
		return;
	}

	let normalized: string;
	try {
		normalized = normalizeCatalogUrl(raw);
	} catch (error) {
		status.textContent = errorMessage(error);
		return;
	}

	const permission = catalogHostPermission(normalized);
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

	await chrome.storage.local.set({
		[CATALOG_URL_STORAGE_KEY]: normalized,
	});
	input.value = normalized;
	status.textContent = "Custom catalog URL saved.";
}

async function resetCatalogUrl(): Promise<void> {
	await chrome.storage.local.remove(CATALOG_URL_STORAGE_KEY);
	input.value = "";
	status.textContent = `Using the default catalog URL: ${resolveCatalogUrl(null)}`;
}

form.addEventListener("submit", (event) => {
	event.preventDefault();
	void saveCatalogUrl().catch((error: unknown) => {
		status.textContent = `Save failed: ${errorMessage(error)}`;
	});
});

resetButton.addEventListener("click", () => {
	void resetCatalogUrl().catch((error: unknown) => {
		status.textContent = `Reset failed: ${errorMessage(error)}`;
	});
});

void refreshFromStorage().catch((error: unknown) => {
	status.textContent = `Failed to read settings: ${errorMessage(error)}`;
});
