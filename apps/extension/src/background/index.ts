import { CATALOG_PORT_NAME, CATALOG_URL_STORAGE_KEY } from "../config";
import { IndexedDbCatalogCache } from "../catalog/cache";
import { createLocalArchiveFetcher, localCatalogUrl } from "../catalog/local";
import { loadCatalog, type CatalogLoadResult } from "../catalog/loader";
import {
	catalogChunkMessages,
	catalogStartMessage,
	isCatalogLoadMessage,
	type CatalogOutboundMessage,
} from "../protocol";
import { resolveCatalogUrl } from "../settings";

const cache = new IndexedDbCatalogCache();
let pendingLoad: Promise<CatalogLoadResult> | null = null;

function globalFetch(url: string, init: RequestInit) {
	return globalThis.fetch(url, init);
}

const fetchLocal = createLocalArchiveFetcher({
	getUrl: () => localCatalogUrl((path) => chrome.runtime.getURL(path)),
	fetch: globalFetch,
});

function loadCurrentCatalog(): Promise<CatalogLoadResult> {
	if (pendingLoad === null) {
		pendingLoad = (async () => {
			const stored = await chrome.storage.local.get(CATALOG_URL_STORAGE_KEY);
			const catalogUrl = resolveCatalogUrl(stored[CATALOG_URL_STORAGE_KEY]);
			return loadCatalog({
				catalogUrl,
				fetch: globalFetch,
				cache,
				fetchLocal,
			});
		})().finally(() => {
			pendingLoad = null;
		});
	}
	return pendingLoad;
}

function sendMessage(
	port: chrome.runtime.Port,
	message: CatalogOutboundMessage,
): boolean {
	try {
		port.postMessage(message);
		return true;
	} catch {
		return false;
	}
}

async function respondToPort(port: chrome.runtime.Port): Promise<void> {
	let result: CatalogLoadResult;
	try {
		result = await loadCurrentCatalog();
	} catch (error) {
		result = {
			status: "unavailable",
			message: error instanceof Error ? error.message : String(error),
		};
	}

	if (result.status === "unavailable") {
		sendMessage(port, {
			type: "catalog:unavailable",
			message: result.message,
		});
		return;
	}

	if (!sendMessage(port, catalogStartMessage(result))) return;
	for (const message of catalogChunkMessages(result.archive)) {
		if (!sendMessage(port, message)) return;
	}
	sendMessage(port, { type: "catalog:done" });
}

chrome.runtime.onConnect.addListener((port) => {
	if (port.name !== CATALOG_PORT_NAME) return;
	port.onMessage.addListener((message: unknown) => {
		if (!isCatalogLoadMessage(message)) return;
		void respondToPort(port);
	});
});
