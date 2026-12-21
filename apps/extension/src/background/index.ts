import { CATALOG_PORT_NAME, CATALOG_URL_STORAGE_KEY } from "../config";
import { IndexedDbCatalogCache } from "../catalog/cache";
import { createLocalArchiveFetcher, localCatalogUrl } from "../catalog/local";
import type { CatalogLoadResult } from "../catalog/loader";
import { CatalogSource } from "../catalog/source";
import {
	catalogUnavailableMessage,
	isCatalogLoadMessage,
	sendCatalogSnapshot,
	type CatalogTransferPort,
} from "../protocol";

const cache = new IndexedDbCatalogCache();

function globalFetch(url: string, init: RequestInit) {
	return globalThis.fetch(url, init);
}

const fetchLocal = createLocalArchiveFetcher({
	getUrl: () => localCatalogUrl((path) => chrome.runtime.getURL(path)),
	fetch: globalFetch,
});

const source = new CatalogSource({
	getStoredUrl: async () =>
		(await chrome.storage.local.get(CATALOG_URL_STORAGE_KEY))[
			CATALOG_URL_STORAGE_KEY
		],
	fetch: globalFetch,
	cache,
	fetchLocal,
});

function chromeTransferPort(port: chrome.runtime.Port): CatalogTransferPort {
	const messageListeners = new Map<
		(message: unknown) => void,
		(message: unknown) => void
	>();
	const disconnectListeners = new Map<() => void, () => void>();
	return {
		postMessage: (message) => port.postMessage(message),
		onMessage: {
			addListener: (listener) => {
				const wrapper = (message: unknown): void => listener(message);
				messageListeners.set(listener, wrapper);
				port.onMessage.addListener(wrapper);
			},
			removeListener: (listener) => {
				const wrapper = messageListeners.get(listener);
				if (wrapper === undefined) return;
				messageListeners.delete(listener);
				port.onMessage.removeListener(wrapper);
			},
		},
		onDisconnect: {
			addListener: (listener) => {
				disconnectListeners.set(listener, listener);
				port.onDisconnect.addListener(listener);
			},
			removeListener: (listener) => {
				if (!disconnectListeners.has(listener)) return;
				disconnectListeners.delete(listener);
				port.onDisconnect.removeListener(listener);
			},
		},
	};
}

function postUnavailable(port: chrome.runtime.Port, message: string): void {
	try {
		port.postMessage(catalogUnavailableMessage(message));
	} catch {
		// The port closed before the error could be delivered.
	}
}

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

async function respondToPort(
	port: chrome.runtime.Port,
	signal: AbortSignal,
): Promise<void> {
	let result: CatalogLoadResult;
	try {
		result = await source.load();
	} catch (error) {
		if (signal.aborted) return;
		result = { status: "unavailable", message: errorMessage(error) };
	}
	if (signal.aborted) return;
	if (result.status === "unavailable") {
		postUnavailable(port, result.message);
		return;
	}
	try {
		await sendCatalogSnapshot(chromeTransferPort(port), result, { signal });
	} catch (error) {
		if (!signal.aborted) postUnavailable(port, errorMessage(error));
	}
}

chrome.storage.onChanged.addListener((changes, areaName) => {
	if (areaName !== "local") return;
	const change = changes[CATALOG_URL_STORAGE_KEY];
	if (change === undefined) return;
	void source.handleUrlChange(change.oldValue, change.newValue);
});

chrome.runtime.onConnect.addListener((port) => {
	if (port.name !== CATALOG_PORT_NAME) return;
	let active: AbortController | null = null;
	const abortActive = (): void => {
		active?.abort();
		active = null;
	};
	port.onDisconnect.addListener(abortActive);
	port.onMessage.addListener((message: unknown) => {
		if (!isCatalogLoadMessage(message)) return;
		abortActive();
		const controller = new AbortController();
		active = controller;
		void respondToPort(port, controller.signal).finally(() => {
			if (active === controller) active = null;
		});
	});
});
