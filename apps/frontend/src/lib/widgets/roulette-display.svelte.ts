import type {
	PublicRouletteRarityResponse,
	PublicRouletteSlotResponse,
} from "@sapa-tv-ru/api-client";

export type RoulettePhase =
	"idle" | "spinning" | "completed" | "error" | "denied";

export type RouletteConnection = "idle" | "connected" | "disconnected";

export type RouletteSlotDisplay = PublicRouletteSlotResponse;
export type RouletteRarityDisplay = PublicRouletteRarityResponse;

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

export type RouletteReadyState = {
	kind: "ready";
	connection: RouletteConnection;
	spin: SpinState;
};

export type RouletteUnavailableState = {
	kind: "unavailable";
	cause: "offline" | "request-failed";
};

export type RouletteDisplayState =
	RouletteReadyState | RouletteUnavailableState;

export type RouletteDeniedState = {
	kind: "denied";
	key: "missing" | "invalid";
};

export type RouletteState = RouletteDisplayState | RouletteDeniedState;

export type SpinEventMessage =
	| {
			type: "spin_started";
			entry_id: number;
			slot_id: number;
			slot_name: string;
			slot_rarity: string;
			user_name: string;
	  }
	| { type: "spin_completed"; entry_id: number }
	| { type: "spin_error"; entry_id: number };

export const TRACK_LENGTH = 56;
const TRACK_TAIL_ITEMS = 8;
export const TRACK_WIN_INDEX = TRACK_LENGTH - TRACK_TAIL_ITEMS;
const IDLE_AFTER_MS = 7_000;

export function buildTrack(
	slots: readonly RouletteSlotDisplay[],
	winningSlotId: number,
	rng: () => number = Math.random,
): TrackItem[] {
	if (slots.length === 0) return [];
	const totalWeight = slots.reduce((sum, s) => sum + s.weight, 0);
	const pick = (): RouletteSlotDisplay => {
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

function initialState(): RouletteDisplayState {
	return {
		kind: "ready",
		connection: "idle",
		spin: { kind: "idle" },
	};
}

export interface AutoComplete {
	afterMs: number;
	run: (_entryId: number) => void;
}

export interface RouletteDisplayOptions {
	autoComplete?: AutoComplete;
	idleAfterMs?: number;
}

export class RouletteDisplay {
	state = $state<RouletteDisplayState>(initialState());
	slots = $state<RouletteSlotDisplay[]>([]);
	rarities = $state<RouletteRarityDisplay[]>([]);

	private readonly autoComplete?: AutoComplete;
	private readonly idleAfterMs: number;
	private currentEntryId: number | null = null;
	private idleTimer: ReturnType<typeof setTimeout> | undefined;

	constructor(options: RouletteDisplayOptions = {}) {
		this.autoComplete = options.autoComplete;
		this.idleAfterMs = options.idleAfterMs ?? IDLE_AFTER_MS;
	}

	get phase(): RoulettePhase {
		const state = this.state;
		return state.kind === "ready" ? state.spin.kind : "idle";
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

	setSlots(slots: RouletteSlotDisplay[]): void {
		this.slots = slots;
	}

	setRarities(rarities: RouletteRarityDisplay[]): void {
		this.rarities = rarities;
	}

	reset(): void {
		this.clearTimer();
		this.currentEntryId = null;
		this.state = initialState();
	}

	stop(): void {
		this.clearTimer();
	}

	setConnection(connection: RouletteConnection): void {
		const state = this.state;
		if (state.kind !== "ready") return;
		this.state = { ...state, connection };
	}

	setUnavailable(cause: RouletteUnavailableState["cause"]): void {
		this.clearTimer();
		this.currentEntryId = null;
		this.state = { kind: "unavailable", cause };
	}

	handleMessage(message: SpinEventMessage): void {
		switch (message.type) {
			case "spin_started":
				if (
					message.entry_id != null &&
					message.user_name &&
					message.slot_name &&
					message.slot_rarity
				) {
					this.setSpinning({
						entry_id: message.entry_id,
						user_name: message.user_name,
						slot_id: message.slot_id ?? null,
						slot_name: message.slot_name,
						slot_rarity: message.slot_rarity,
					});
				}
				break;
			case "spin_completed":
				if (message.entry_id === this.currentEntryId) this.setCompleted();
				break;
			case "spin_error":
				if (message.entry_id === this.currentEntryId) this.setSpinError();
				break;
		}
	}

	private clearTimer(): void {
		clearTimeout(this.idleTimer);
		this.idleTimer = undefined;
	}

	private setIdle(): void {
		this.clearTimer();
		this.currentEntryId = null;
		const state = this.state;
		if (state.kind !== "ready") return;
		this.state = { ...state, spin: { kind: "idle" } };
	}

	private setSpinning(data: SpinInfo): void {
		const state = this.state;
		if (state.kind !== "ready") return;
		this.clearTimer();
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
		if (!this.autoComplete) return;
		const autoComplete = this.autoComplete;
		this.idleTimer = setTimeout(() => {
			if (this.currentEntryId === data.entry_id) {
				autoComplete.run(data.entry_id);
				this.setCompleted();
			}
		}, autoComplete.afterMs);
	}

	private setCompleted(): void {
		this.clearTimer();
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
		this.clearTimer();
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
}
