import { WS_URL, wapi } from "#lib/api";
import { HttpError, NetworkError, TimeoutError } from "@sapa-tv-ru/api-client";
import {
	connectWs,
	type SocketLike,
	type WsClient,
	type WsServerMessage,
} from "@sapa-tv-ru/ws-client";
import {
	RouletteDisplay,
	type RouletteDeniedState,
	type RoulettePhase,
	type RouletteState,
	type SpinInfo,
	type TrackItem,
} from "./roulette-display.svelte";

export {
	buildTrack,
	TRACK_LENGTH,
	TRACK_WIN_INDEX,
	type RouletteConnection,
	type RouletteDeniedState,
	type RoulettePhase,
	type RouletteState,
	type SpinInfo,
	type SpinState,
	type TrackItem,
} from "./roulette-display.svelte";

const AUTO_COMPLETE_MS = 10_000;
const IDLE_AFTER_MS = 7_000;
const HTTP_UNAUTHORIZED = 401;

export interface RouletteStoreOptions {
	websocket?: new (_url: string) => SocketLike;
	autoCompleteMs?: number;
	idleAfterMs?: number;
}

export class RouletteStore {
	private readonly display: RouletteDisplay;
	private readonly accessKey: string;
	private readonly wapiAuth: { headers: Record<string, string> };
	private readonly socketFactory?: new (
		_url: string,
	) => SocketLike;
	private denied = $state<RouletteDeniedState | null>(null);
	private ws: WsClient | null = null;

	constructor(accessKey: string, options: RouletteStoreOptions = {}) {
		this.accessKey = accessKey;
		this.socketFactory = options.websocket;
		this.wapiAuth = { headers: { Authorization: `Bearer ${accessKey}` } };
		this.display = new RouletteDisplay({
			autoComplete: {
				afterMs: options.autoCompleteMs ?? AUTO_COMPLETE_MS,
				run: (entryId) => {
					void wapi.complete(entryId, this.wapiAuth);
				},
			},
			idleAfterMs: options.idleAfterMs ?? IDLE_AFTER_MS,
		});
	}

	get state(): RouletteState {
		return this.denied ?? this.display.state;
	}

	get slots() {
		return this.display.slots;
	}

	get rarities() {
		return this.display.rarities;
	}

	get phase(): RoulettePhase {
		const state = this.state;
		if (state.kind === "denied") return "denied";
		return this.display.phase;
	}

	get spin(): SpinInfo | null {
		return this.display.spin;
	}

	get track(): TrackItem[] {
		return this.display.track;
	}

	start(): void {
		if (!this.accessKey) {
			this.failAuth();
			return;
		}
		void this.verifyKeyAndConnect();
	}

	stop(): void {
		this.display.stop();
		this.ws?.close();
		this.ws = null;
	}

	handleMessage(message: WsServerMessage): void {
		if (message.type !== "queue_entry") return;
		const { entry, spin } = message;
		switch (entry.status) {
			case "Spinning":
				if (!spin) return;
				this.display.handleMessage({
					type: "spin_started",
					entry_id: entry.id,
					slot_id: spin.slot_id,
					slot_name: spin.slot_name,
					slot_rarity: spin.slot_rarity,
					user_name: entry.user_name,
				});
				break;
			case "Completed":
				this.display.handleMessage({
					type: "spin_completed",
					entry_id: entry.id,
				});
				break;
			case "Error":
				this.display.handleMessage({
					type: "spin_error",
					entry_id: entry.id,
				});
				break;
		}
	}

	private failAuth(): void {
		this.ws?.close();
		this.ws = null;
		this.display.stop();
		this.denied = {
			kind: "denied",
			key: this.accessKey ? "invalid" : "missing",
		};
	}

	private async verifyKeyAndConnect(): Promise<void> {
		const res = await wapi.list(undefined, this.wapiAuth);
		res.match(
			() => {
				this.denied = null;
				this.display.reset();
				void this.loadSlots();
				this.connectSocket();
			},
			(err) => {
				if (err instanceof HttpError && err.status === HTTP_UNAUTHORIZED) {
					this.failAuth();
					return;
				}
				this.denied = null;
				if (err instanceof NetworkError || err instanceof TimeoutError) {
					this.display.setUnavailable("offline");
					return;
				}
				this.display.setUnavailable("request-failed");
			},
		);
	}

	private async loadSlots(): Promise<void> {
		const [slotsRes, raritiesRes] = await Promise.all([
			wapi.listSlots(this.wapiAuth),
			wapi.listRarities(this.wapiAuth),
		]);
		slotsRes.match(
			(slots) => this.display.setSlots(slots),
			() => {},
		);
		raritiesRes.match(
			(rarities) => this.display.setRarities(rarities),
			() => {},
		);
	}

	private connectSocket(): void {
		if (this.ws) return;
		this.ws = connectWs({
			url: WS_URL,
			token: this.accessKey,
			role: "widget",
			onMessage: (message) => this.handleMessage(message),
			onState: (state) =>
				this.display.setConnection(
					state === "connected" ? "connected" : "disconnected",
				),
			onAuthError: () => this.failAuth(),
			socketFactory: this.socketFactory,
		});
	}
}
