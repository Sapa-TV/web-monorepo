import { CATALOG_PORT_NAME } from "../config";
import { fromChromePort, requestCatalogFromBackground } from "./catalog-client";
import { createContentCatalog, type ContentCatalog } from "./catalog-state";

const MESSAGE_SOURCE = "sapa-extension";

let currentCatalog: ContentCatalog | null = null;

export function getCurrentCatalog(): ContentCatalog | null {
	return currentCatalog;
}

async function loadCatalogIntoContent(): Promise<void> {
	const port = chrome.runtime.connect({ name: CATALOG_PORT_NAME });
	const result = await requestCatalogFromBackground(fromChromePort(port));
	if (result.status === "unavailable") {
		console.warn(`Catalog unavailable: ${result.message}`);
		window.postMessage(
			{
				source: MESSAGE_SOURCE,
				type: "catalog-unavailable",
				message: result.message,
			},
			"*",
		);
		return;
	}
	currentCatalog = createContentCatalog(result);
	window.postMessage(
		{
			source: MESSAGE_SOURCE,
			type: "catalog-ready",
			status: currentCatalog.status,
			etag: currentCatalog.etag,
			manifest: currentCatalog.manifest,
			assets: Array.from(currentCatalog.assets.keys()),
		},
		"*",
	);
}

void loadCatalogIntoContent().catch((error: unknown) => {
	console.warn("Catalog loading failed:", error);
});
