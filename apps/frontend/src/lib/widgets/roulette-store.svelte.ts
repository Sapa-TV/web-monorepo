import { WS_URL, wapi } from "#lib/api";
import {
	HttpError,
	NetworkError,
	TimeoutError,
	type RarityResponse,
	type RouletteSlotResponse,
} from "@sapa-tv-ru/api-client";
import {
	connectWs,
	type SocketLike,
	type WsClient,
	type WsServerMessage,
} from "@sapa-tv-ru/ws-client";

export type RoulettePhase =
	"idle" | "spinning" | "completed" | "error" | "denied";

export type RouletteConnection = "idle" | "connected" | "disconnected";

export interface SpinInfo {
	entry_id: number;
	user_name: string;
	slot_id: number | null;
	slot_name: string;
	slot_rarity: string;
}

export interface TrackItem {
	key: number;
	slot_id: number;
	name: string;
	rarity_id: number;
}

export type SpinState =
	| { kind: "idle" }
	| { kind: "spinning"; spin: SpinInfo; track: TrackItem[] }
	| { kind: "completed"; spin: SpinInfo; track: TrackItem[] }
	| { kind: "error"; spin: SpinInfo; track: TrackItem[] };

export type RouletteState =
	| { kind: "ready"; connection: RouletteConnection; spin: SpinState }
	| { kind: "unavailable"; cause: "offline" | "request-failed" }
	| { kind: "denied"; key: "missing" | "invalid" };

export const TRACK_LENGTH = 56;
const TRACK_TAIL_ITEMS = 8;
export const TRACK_WIN_INDEX = TRACK_LENGTH - TRACK_TAIL_ITEMS;

export function buildTrack(
	slots: RouletteSlotResponse[],
	winningSlotId: number,
	rng: () => number = Math.random,
): TrackItem[] {
	if (slots.length === 0) return [];
	const totalWeight = slots.reduce((sum, s) => sum + s.weight, 0);
	const pick = (): RouletteSlotResponse => {
		if (totalWeight <= 0) return slots[Math.floor(rng() * slots.length)];
		let roll = rng() * totalWeight;
		for (const slot of slots) {
			roll -= slot.weight;
			if (roll < 0) return slot;
		}
		return slots[slots.length - 1];
	};
	const winner =
		slots.find((s) => s.id === winningSlotId) ?? slots[slots.length - 1];
	return Array.from({ length: TRACK_LENGTH }, (_, i) => {
		const slot = i === TRACK_WIN_INDEX ? winner : pick();
		return {
			key: i,
			slot_id: slot.id,
			name: slot.name,
			rarity_id: slot.rarity_id,
		};
	});
}

const AUTO_COMPLETE_MS = 10_000;
const IDLE_AFTER_MS = 7_000;
const HTTP_UNAUTHORIZED = 401;

export interface RouletteStoreOptions {
	websocket?: new (_url: string) => SocketLike;
	autoCompleteMs?: number;
	idleAfterMs?: number;
}

function initialState(): RouletteState {
	return {
		kind: "ready",
		connection: "idle",
		spin: { kind: "idle" },
	};
}

export class RouletteStore {
	state = $state<RouletteState>(initialState());
	slots = $state<RouletteSlotResponse[]>([]);
	rarities = $state<RarityResponse[]>([]);

	private readonly accessKey: string;
	private readonly wapiAuth: { headers: Record<string, string> };
	private readonly autoCompleteMs: number;
	private readonly idleAfterMs: number;
	private readonly socketFactory?: new (
		_url: string,
	) => SocketLike;

	private ws: WsClient | null = null;
	private currentEntryId: number | null = null;
	private idleTimer: ReturnType<typeof setTimeout> | undefined;

	constructor(accessKey: string, options: RouletteStoreOptions = {}) {
		this.accessKey = accessKey;
		this.autoCompleteMs = options.autoCompleteMs ?? AUTO_COMPLETE_MS;
		this.idleAfterMs = options.idleAfterMs ?? IDLE_AFTER_MS;
		this.socketFactory = options.websocket;
		this.wapiAuth = { headers: { Authorization: `Bearer ${accessKey}` } };
	}

	get phase(): RoulettePhase {
		const state = this.state;
		if (state.kind === "denied") return "denied";
		if (state.kind === "unavailable") return "idle";
		return state.spin.kind;
	}

	get spin(): SpinInfo | null {
		const state = this.state;
		if (state.kind !== "ready" || state.spin.kind === "idle") return null;
		return state.spin.spin;
	}

	get track(): TrackItem[] {
		const state = this.state;
		if (state.kind !== "ready" || state.spin.kind === "idle") return [];
		return state.spin.track;
	}

	start(): void {
		if (!this.accessKey) {
			this.failAuth();
			return;
		}
		void this.verifyKeyAndConnect();
	}

	stop(): void {
		clearTimeout(this.idleTimer);
		this.ws?.close();
		this.ws = null;
	}

	handleMessage(d: WsServerMessage): void {
		switch (d.type) {
			case "spin_started":
				if (d.entry_id != null && d.user_name && d.slot_name && d.slot_rarity) {
					this.setSpinning({
						entry_id: d.entry_id,
						user_name: d.user_name,
						slot_id: d.slot_id ?? null,
						slot_name: d.slot_name,
						slot_rarity: d.slot_rarity,
					});
				}
				break;
			case "spin_completed":
				if (d.entry_id === this.currentEntryId) this.setCompleted();
				break;
			case "spin_error":
				if (d.entry_id === this.currentEntryId) this.setSpinError();
				break;
		}
	}

	private setIdle(): void {
		clearTimeout(this.idleTimer);
		this.currentEntryId = null;
		const state = this.state;
		if (state.kind !== "ready") return;
		this.state = { ...state, spin: { kind: "idle" } };
	}

	private failAuth(): void {
		this.ws?.close();
		this.ws = null;
		clearTimeout(this.idleTimer);
		this.currentEntryId = null;
		this.state = {
			kind: "denied",
			key: this.accessKey ? "invalid" : "missing",
		};
	}

	private setReadyConnection(connection: RouletteConnection): void {
		const state = this.state;
		if (state.kind !== "ready") return;
		this.state = { ...state, connection };
	}

	private setSpinning(data: SpinInfo): void {
		const state = this.state;
		if (state.kind !== "ready") return;
		clearTimeout(this.idleTimer);
		this.currentEntryId = data.entry_id;
		const winning =
			data.slot_id != null
				? this.slots.find((s) => s.id === data.slot_id)
				: this.slots.find((s) => s.name === data.slot_name);
		this.state = {
			...state,
			spin: {
				kind: "spinning",
				spin: data,
				track: winning ? buildTrack(this.slots, winning.id) : [],
			},
		};
		this.idleTimer = setTimeout(() => {
			if (this.currentEntryId === data.entry_id) {
				void wapi.complete(data.entry_id, this.wapiAuth);
				this.setCompleted();
			}
		}, this.autoCompleteMs);
	}

	private setCompleted(): void {
		clearTimeout(this.idleTimer);
		const state = this.state;
		if (state.kind !== "ready" || state.spin.kind === "idle") return;
		this.state = {
			...state,
			spin: {
				kind: "completed",
				spin: state.spin.spin,
				track: state.spin.track,
			},
		};
		this.idleTimer = setTimeout(() => this.setIdle(), this.idleAfterMs);
	}

	private setSpinError(): void {
		clearTimeout(this.idleTimer);
		const state = this.state;
		if (state.kind !== "ready" || state.spin.kind === "idle") return;
		this.state = {
			...state,
			spin: {
				kind: "error",
				spin: state.spin.spin,
				track: state.spin.track,
			},
		};
		this.idleTimer = setTimeout(() => this.setIdle(), this.idleAfterMs);
	}

	private async verifyKeyAndConnect(): Promise<void> {
		const res = await wapi.list(undefined, this.wapiAuth);
		res.match(
			() => {
				this.state = initialState();
				void this.loadSlots();
				this.connectSocket();
			},
			(err) => {
				if (err instanceof HttpError && err.status === HTTP_UNAUTHORIZED) {
					this.failAuth();
					return;
				}
				if (err instanceof NetworkError || err instanceof TimeoutError) {
					this.state = { kind: "unavailable", cause: "offline" };
					return;
				}
				this.state = { kind: "unavailable", cause: "request-failed" };
			},
		);
	}

	private async loadSlots(): Promise<void> {
		const [slotsRes, raritiesRes] = await Promise.all([
			wapi.listSlots(this.wapiAuth),
			wapi.listRarities(this.wapiAuth),
		]);
		slotsRes.match(
			(slots) => {
				this.slots = slots;
			},
			() => {},
		);
		raritiesRes.match(
			(rarities) => {
				this.rarities = rarities;
			},
			() => {},
		);
	}

	private connectSocket() {
		if (this.ws) return;
		this.ws = connectWs({
			url: WS_URL,
			token: this.accessKey,
			role: "widget",
			onMessage: (m) => this.handleMessage(m),
			onState: (state) =>
				this.setReadyConnection(
					state === "connected" ? "connected" : "disconnected",
				),
			onAuthError: () => this.failAuth(),
			socketFactory: this.socketFactory,
		});
	}
}
