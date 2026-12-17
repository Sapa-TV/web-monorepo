import type { CatalogLoadResult } from "../catalog/loader";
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
): Promise<CatalogLoadResult> {
	return new Promise<CatalogLoadResult>((resolve) => {
		const collector = new CatalogMessageCollector();
		let settled = false;

		const finish = (result: CatalogLoadResult): void => {
			if (settled) return;
			settled = true;
			port.disconnect?.();
			resolve(result);
		};

		port.onMessage.addListener((message) => {
			if (settled) return;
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
			port.postMessage(query);
		} catch (error) {
			finish({ status: "unavailable", message: errorMessage(error) });
		}
	});
}
