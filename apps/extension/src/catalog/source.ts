import { loadCatalog, type CatalogLoadResult } from "./loader";
import type { CatalogCache } from "./cache";
import type { CatalogFetch } from "./remote";
import { resolveCatalogIdentity, type CatalogIdentity } from "../settings";

export interface CatalogSourceOptions {
	getStoredUrl: () => Promise<unknown>;
	fetch: CatalogFetch;
	cache: CatalogCache;
	fetchLocal: () => Promise<Uint8Array | null>;
	timeoutMs?: number;
	warn?: (message: string) => void;
}

interface PendingLoad {
	identity: CatalogIdentity;
	controller: AbortController;
	promise: Promise<CatalogLoadResult>;
}

export class CatalogSource {
	private pending: PendingLoad | null = null;
	private readonly options: CatalogSourceOptions;

	constructor(options: CatalogSourceOptions) {
		this.options = options;
	}

	load(): Promise<CatalogLoadResult> {
		return this.startLoad();
	}

	private async startLoad(): Promise<CatalogLoadResult> {
		const stored = await this.options.getStoredUrl();
		const identity = resolveCatalogIdentity(stored);
		if (this.pending?.identity.cacheKey === identity.cacheKey) {
			return this.pending.promise;
		}
		this.cancelPending();
		const controller = new AbortController();
		const promise = loadCatalog({
			catalogUrl: identity.url,
			fetch: this.options.fetch,
			cache: this.options.cache,
			fetchLocal: this.options.fetchLocal,
			timeoutMs: this.options.timeoutMs,
			signal: controller.signal,
			warn: this.options.warn,
		});
		const pending: PendingLoad = { identity, controller, promise };
		this.pending = pending;
		try {
			return await promise;
		} finally {
			if (this.pending === pending) this.pending = null;
		}
	}

	async handleUrlChange(
		previousValue: unknown,
		nextValue: unknown,
	): Promise<void> {
		const previous = resolveCatalogIdentity(previousValue);
		const next = resolveCatalogIdentity(nextValue);
		if (previous.cacheKey === next.cacheKey) return;
		if (
			this.pending !== null &&
			this.pending.identity.cacheKey !== next.cacheKey
		) {
			this.pending.controller.abort();
			this.pending = null;
		}
		try {
			await this.options.cache.delete(previous.cacheKey);
		} catch (error) {
			const message = `catalog cache delete failed: ${
				error instanceof Error ? error.message : String(error)
			}`;
			const warn = this.options.warn ?? ((text: string) => console.warn(text));
			warn(message);
		}
	}

	cancelPending(): void {
		if (this.pending === null) return;
		const pending = this.pending;
		this.pending = null;
		pending.controller.abort();
	}
}
