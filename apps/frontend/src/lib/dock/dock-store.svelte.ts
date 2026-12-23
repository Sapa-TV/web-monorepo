import { WS_URL, wapi, type QueueEntry } from "#lib/api";
import { QueueStatus } from "@sapa-tv-ru/api-client";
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

type QueueEntryMessage = Extract<WsServerMessage, { type: "queue_entry" }>;

function queueStatus(
	status: QueueEntryMessage["entry"]["status"],
): QueueStatus {
	switch (status) {
		case "Pending":
			return QueueStatus.Pending;
		case "Spinning":
			return QueueStatus.Spinning;
		case "Completed":
			return QueueStatus.Completed;
		case "Error":
			return QueueStatus.Error;
		case "Cancelled":
			return QueueStatus.Cancelled;
	}
}

type QueueDelta =
	| {
			kind: "entry";
			entry: QueueEntry;
			spin: QueueEntryMessage["spin"];
			revision: number;
	  }
	| { kind: "purged"; entryIds: number[]; revision: number };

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
	| { kind: "spin-error"; entryId: number | undefined }
	| {
			kind: "rule-triggered";
			ruleId: number;
			ruleName: string;
			userName: string;
	  }
	| {
			kind: "action-finished";
			actionId: number;
			succeeded: boolean;
			error: string | undefined;
	  };

export type DockEvent = DockEventPayload & { at: number };

const LOG_LIMIT = 50;
const INDEX_NOT_FOUND = -1;

export interface DockStoreOptions {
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
	private readonly socketFactory?: new (
		_url: string,
	) => SocketLike;

	private ws: WsClient | null = null;
	private started = false;
	private syncing = false;
	private buffered: QueueDelta[] = [];
	private lastRevision = 0;
	private syncInFlight: Promise<void> | null = null;
	private syncRequested = false;

	constructor(accessKey: string, options: DockStoreOptions = {}) {
		this.accessKey = accessKey;
		this.socketFactory = options.websocket;
		this.wapiAuth = { headers: { Authorization: `Bearer ${accessKey}` } };
	}

	start(): void {
		if (this.started) return;
		this.started = true;
		void this.loadAll();
		this.connectSocket();
	}

	stop(): void {
		this.started = false;
		this.ws?.close();
		this.ws = null;
		this.connection = { kind: "disconnected" };
	}

	async loadAll(): Promise<void> {
		this.syncRequested = true;
		if (this.syncInFlight) return this.syncInFlight;
		const run = (async () => {
			while (this.syncRequested) {
				this.syncRequested = false;
				await this.syncOnce();
			}
			this.syncInFlight = null;
		})();
		this.syncInFlight = run;
		return run;
	}

	private async syncOnce(): Promise<void> {
		this.syncing = true;
		this.buffered = [];
		const listRes = await wapi.list(undefined, this.wapiAuth);
		this.syncing = false;
		let snapshotLoaded = false;
		listRes.match(
			(data) => {
				this.keyState = "ok";
				this.queue = { kind: "loaded", entries: data.entries };
				this.lastRevision = data.revision;
				snapshotLoaded = true;
			},
			(err) => {
				if (normalizeApiError(err).kind === ApiErrorKind.Unauthorized) {
					this.keyState = this.accessKey ? "bad" : "missing";
				}
			},
		);
		const buffered = this.buffered;
		this.buffered = [];
		if (snapshotLoaded) {
			buffered.sort((a, b) => a.revision - b.revision);
		}
		for (const delta of buffered) {
			this.applyQueueDelta(delta);
		}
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
			case "auth_ok":
				void this.loadAll();
				break;
			case "queue_entry":
				this.handleDelta({
					kind: "entry",
					entry: {
						...d.entry,
						status: queueStatus(d.entry.status),
					},
					spin: d.spin ?? null,
					revision: d.revision,
				});
				break;
			case "queue_purged":
				this.handleDelta({
					kind: "purged",
					entryIds: d.entry_ids,
					revision: d.revision,
				});
				break;
			case "rule_triggered":
				this.addEvent({
					kind: "rule-triggered",
					ruleId: d.rule_id,
					ruleName: d.rule_name,
					userName: d.user_name,
				});
				break;
			case "action_finished":
				this.addEvent({
					kind: "action-finished",
					actionId: d.action_id,
					succeeded: d.outcome.status === "succeeded",
					error: d.outcome.status === "failed" ? d.outcome.error : undefined,
				});
				break;
			case "platform_event":
				break;
		}
	}

	private logSpin(entry: QueueEntry, spin: QueueEntryMessage["spin"]): void {
		switch (entry.status) {
			case "Spinning":
				this.addEvent({
					kind: "spin-started",
					entryId: entry.id,
					userName: entry.user_name,
					slotName: spin?.slot_name,
				});
				break;
			case "Completed":
				this.addEvent({
					kind: "spin-completed",
					entryId: entry.id,
				});
				break;
			case "Error":
				this.addEvent({ kind: "spin-error", entryId: entry.id });
				break;
		}
	}

	private handleDelta(delta: QueueDelta): void {
		if (this.syncing) {
			this.buffered.push(delta);
			return;
		}
		this.applyQueueDelta(delta);
	}

	private applyQueueDelta(delta: QueueDelta): void {
		if (delta.revision <= this.lastRevision) return;
		this.lastRevision = delta.revision;
		if (delta.kind === "entry") {
			this.logSpin(delta.entry, delta.spin);
		}
		if (this.queue.kind !== "loaded") return;
		if (delta.kind === "purged") {
			this.queue = {
				kind: "loaded",
				entries: this.queue.entries.filter(
					(e) => !delta.entryIds.includes(e.id),
				),
			};
			return;
		}
		const entries = [...this.queue.entries];
		const index = entries.findIndex((e) => e.id === delta.entry.id);
		if (index === INDEX_NOT_FOUND) {
			entries.push(delta.entry);
			entries.sort((a, b) => a.id - b.id);
		} else {
			entries[index] = delta.entry;
		}
		this.queue = { kind: "loaded", entries };
	}
}
