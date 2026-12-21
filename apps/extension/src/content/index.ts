import { CATALOG_PORT_NAME } from "../config";
import { fromChromePort, requestCatalogFromBackground } from "./catalog-client";
import { createContentCatalog, type ContentCatalog } from "./catalog-state";

let currentCatalog: ContentCatalog | null = null;

function disposeCurrentCatalog(): void {
	currentCatalog?.dispose();
	currentCatalog = null;
}

async function loadCatalogIntoContent(): Promise<void> {
	const port = chrome.runtime.connect({ name: CATALOG_PORT_NAME });
	const result = await requestCatalogFromBackground(fromChromePort(port));
	if (result.status === "unavailable") {
		console.warn(`Catalog unavailable: ${result.message}`);
		return;
	}
	const nextCatalog = createContentCatalog(result);
	disposeCurrentCatalog();
	currentCatalog = nextCatalog;
}

window.addEventListener("pagehide", disposeCurrentCatalog);

void loadCatalogIntoContent().catch((error: unknown) => {
	console.warn("Catalog loading failed:", error);
});
