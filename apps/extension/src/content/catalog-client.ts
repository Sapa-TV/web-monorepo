import type { CatalogLoadResult } from "../catalog/loader";
import { CATALOG_TRANSFER_TIMEOUT_MS } from "../config";
import { CatalogMessageCollector, type CatalogLoadMessage } from "../protocol";

export interface CatalogPort {
	postMessage(message: unknown): void;
	disconnect?(): void;
	onMessage: { addListener(listener: (message: unknown) => void): void };
	onDisconnect: { addListener(listener: () => void): void };
}

export function fromChromePort(port: chrome.runtime.Port): CatalogPort {
	return {
		postMessage: (message) => port.postMessage(message),
		disconnect: () => port.disconnect(),
		onMessage: {
			addListener: (listener) =>
				port.onMessage.addListener((message: unknown) => listener(message)),
		},
		onDisconnect: {
			addListener: (listener) => port.onDisconnect.addListener(listener),
		},
	};
}

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

export function requestCatalogFromBackground(
	port: CatalogPort,
	timeoutMs = CATALOG_TRANSFER_TIMEOUT_MS,
): Promise<CatalogLoadResult> {
	return new Promise<CatalogLoadResult>((resolve) => {
		let settled = false;
		let timer: ReturnType<typeof setTimeout> | null = null;

		const finish = (result: CatalogLoadResult): void => {
			if (settled) return;
			settled = true;
			if (timer !== null) clearTimeout(timer);
			try {
				port.disconnect?.();
			} catch {
				// The port may already be closed.
			}
			resolve(result);
		};
		const armTimer = (): void => {
			if (timer !== null) clearTimeout(timer);
			timer = setTimeout(() => {
				finish({
					status: "unavailable",
					message: "Catalog transfer timed out.",
				});
			}, timeoutMs);
		};
		const collector = new CatalogMessageCollector((ack) => {
			if (settled) return;
			try {
				port.postMessage(ack);
				armTimer();
			} catch (error) {
				finish({ status: "unavailable", message: errorMessage(error) });
			}
		});

		port.onMessage.addListener((message) => {
			if (settled) return;
			armTimer();
			try {
				const result = collector.handle(message);
				if (result !== null) finish(result);
			} catch (error) {
				finish({ status: "unavailable", message: errorMessage(error) });
			}
		});

		port.onDisconnect.addListener(() => {
			if (settled) return;
			finish({
				status: "unavailable",
				message: "Background catalog connection closed.",
			});
		});

		const query: CatalogLoadMessage = { type: "catalog:load" };
		try {
			armTimer();
			port.postMessage(query);
		} catch (error) {
			finish({ status: "unavailable", message: errorMessage(error) });
		}
	});
}
