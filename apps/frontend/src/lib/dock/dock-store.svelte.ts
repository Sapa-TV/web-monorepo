import { WS_URL, wapi, type QueueEntry } from "#lib/api";
import {
	ApiErrorKind,
	normalizeApiError,
	type ApiError,
} from "#lib/internal/api-error";
import {
	connectWs,
	type SocketLike,
	type WsClient,
	type WsServerMessage,
} from "@sapa-tv-ru/ws-client";

export type KeyState = "unknown" | "ok" | "missing" | "bad";

export type DockConnection =
	| {
			kind: "connected";
			widgetOnline: boolean;
			overlayOnline: boolean;
	  }
	| { kind: "disconnected" };

export type DequeueState =
	| { kind: "initial" }
	| { kind: "spinning" }
	| { kind: "next"; user: string; platform: number | null }
	| { kind: "empty" };

type QueueState =
	{ kind: "unloaded" } | { kind: "loaded"; entries: QueueEntry[] };

export type DockEventPayload =
	| {
			kind: "dequeue";
			entryId: number;
			userName: string;
			slotName: string | undefined;
	  }
	| { kind: "dequeue-failed"; error: ApiError }
	| { kind: "complete"; entryId: number }
	| { kind: "complete-failed"; entryId: number; error: ApiError }
	| { kind: "cancel"; entryId: number }
	| { kind: "cancel-failed"; entryId: number; error: ApiError }
	| { kind: "enqueue"; name: string }
	| { kind: "enqueue-failed"; error: ApiError }
	| {
			kind: "spin-started";
			entryId: number | undefined;
			userName: string | undefined;
			slotName: string | undefined;
	  }
	| { kind: "spin-completed"; entryId: number | undefined }
	| { kind: "spin-error"; entryId: number | undefined };

export type DockEvent = DockEventPayload & { at: number };

const LOG_LIMIT = 50;
const DEFAULT_POLL_INTERVAL_MS = 10_000;

export interface DockStoreOptions {
	pollIntervalMs?: number;
	websocket?: new (_url: string) => SocketLike;
}

export class DockStore {
	keyState = $state<KeyState>("unknown");
	connection = $state<DockConnection>({ kind: "disconnected" });
	dequeueBusy = $state(false);
	enqueueBusy = $state(false);
	events = $state<DockEvent[]>([]);
	private queue = $state<QueueState>({ kind: "unloaded" });

	entries = $derived<QueueEntry[]>(
		this.queue.kind === "loaded" ? this.queue.entries : [],
	);

	connState = $derived<"connected" | "disconnected">(
		this.connection.kind === "connected" ? "connected" : "disconnected",
	);

	widgetOnline = $derived(
		this.connection.kind === "connected" && this.connection.widgetOnline,
	);

	overlayOnline = $derived(
		this.connection.kind === "connected" && this.connection.overlayOnline,
	);

	active = $derived(
		this.entries.filter(
			(e) =>
				e.status === "Pending" ||
				e.status === "Spinning" ||
				e.status === "Error",
		),
	);

	done = $derived(
		this.entries.filter(
			(e) => e.status === "Completed" || e.status === "Cancelled",
		),
	);

	dequeueState = $derived.by<DequeueState>(() => {
		if (this.queue.kind === "unloaded") return { kind: "initial" };
		if (this.entries.some((e) => e.status === "Spinning")) {
			return { kind: "spinning" };
		}
		const next = this.entries.find(
			(e) => e.status === "Error" || e.status === "Pending",
		);
		if (!next) return { kind: "empty" };
		return {
			kind: "next",
			user: next.user_name || "",
			platform: next.platform ?? null,
		};
	});

	private readonly accessKey: string;
	private readonly wapiAuth: { headers: Record<string, string> };
	private readonly pollIntervalMs: number;
	private readonly socketFactory?: new (
		_url: string,
	) => SocketLike;

	private ws: WsClient | null = null;
	private pollTimer: ReturnType<typeof setInterval> | undefined;
	private started = false;

	constructor(accessKey: string, options: DockStoreOptions = {}) {
		this.accessKey = accessKey;
		this.pollIntervalMs = options.pollIntervalMs ?? DEFAULT_POLL_INTERVAL_MS;
		this.socketFactory = options.websocket;
		this.wapiAuth = { headers: { Authorization: `Bearer ${accessKey}` } };
	}

	start(): void {
		if (this.started) return;
		this.started = true;
		void this.loadAll();
		this.pollTimer = setInterval(
			() => void this.loadAll(),
			this.pollIntervalMs,
		);
		this.connectSocket();
	}

	stop(): void {
		clearInterval(this.pollTimer);
		this.ws?.close();
		this.ws = null;
		this.connection = { kind: "disconnected" };
	}

	async loadAll(): Promise<void> {
		const listRes = await wapi.list(undefined, this.wapiAuth);

		listRes.match(
			(data) => {
				this.keyState = "ok";
				this.queue = { kind: "loaded", entries: data.entries };
			},
			(err) => {
				if (normalizeApiError(err).kind === ApiErrorKind.Unauthorized) {
					this.keyState = this.accessKey ? "bad" : "missing";
				}
			},
		);
	}

	async dequeueNext(): Promise<void> {
		this.dequeueBusy = true;
		const res = await wapi.dequeueNext(this.wapiAuth);
		res.match(
			(data) =>
				this.addEvent({
					kind: "dequeue",
					entryId: data.entry.id,
					userName: data.entry.user_name,
					slotName: data.slot?.name,
				}),
			(err) =>
				this.addEvent({
					kind: "dequeue-failed",
					error: normalizeApiError(err),
				}),
		);
		await this.loadAll();
		this.dequeueBusy = false;
	}

	async complete(id: number): Promise<void> {
		const res = await wapi.complete(id, this.wapiAuth);
		res.match(
			() => this.addEvent({ kind: "complete", entryId: id }),
			(err) =>
				this.addEvent({
					kind: "complete-failed",
					entryId: id,
					error: normalizeApiError(err),
				}),
		);
		await this.loadAll();
	}

	async cancel(id: number): Promise<void> {
		const res = await wapi.cancel(id, this.wapiAuth);
		res.match(
			() => this.addEvent({ kind: "cancel", entryId: id }),
			(err) =>
				this.addEvent({
					kind: "cancel-failed",
					entryId: id,
					error: normalizeApiError(err),
				}),
		);
		await this.loadAll();
	}

	async enqueue(name: string): Promise<boolean> {
		const trimmed = name.trim();
		if (!trimmed) return false;
		this.enqueueBusy = true;
		const res = await wapi.enqueueAnonymous({ name: trimmed }, this.wapiAuth);
		let added = false;
		res.match(
			() => {
				added = true;
				this.addEvent({ kind: "enqueue", name: trimmed });
			},
			(err) =>
				this.addEvent({
					kind: "enqueue-failed",
					error: normalizeApiError(err),
				}),
		);
		await this.loadAll();
		this.enqueueBusy = false;
		return added;
	}

	private addEvent(event: DockEventPayload): void {
		this.events = [{ at: Date.now(), ...event }, ...this.events].slice(
			0,
			LOG_LIMIT,
		);
	}

	private connectSocket() {
		this.ws = connectWs({
			url: WS_URL,
			token: this.accessKey,
			role: "dock",
			onMessage: (m) => this.handleMessage(m),
			onState: (state) => {
				this.connection =
					state === "connected"
						? {
								kind: "connected",
								widgetOnline: false,
								overlayOnline: false,
							}
						: { kind: "disconnected" };
			},
			onAuthError: () => {
				this.keyState = this.accessKey ? "bad" : "missing";
				this.connection = { kind: "disconnected" };
				this.ws?.close();
				this.ws = null;
			},
			socketFactory: this.socketFactory,
		});
	}

	private handleMessage(d: WsServerMessage): void {
		switch (d.type) {
			case "presence":
				if (this.connection.kind === "connected") {
					this.connection = {
						kind: "connected",
						widgetOnline: (d.widget_count ?? 0) > 0,
						overlayOnline: (d.overlay_count ?? 0) > 0,
					};
				}
				break;
			case "spin_started":
				this.addEvent({
					kind: "spin-started",
					entryId: d.entry_id,
					userName: d.user_name,
					slotName: d.slot_name,
				});
				void this.loadAll();
				break;
			case "spin_completed":
				this.addEvent({ kind: "spin-completed", entryId: d.entry_id });
				void this.loadAll();
				break;
			case "spin_error":
				this.addEvent({ kind: "spin-error", entryId: d.entry_id });
				void this.loadAll();
				break;
		}
	}
}
