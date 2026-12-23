import { PUBLIC_WS_URL, wapi } from "#lib/api";
import { NetworkError, TimeoutError } from "@sapa-tv-ru/api-client";
import {
	connectPublicWs,
	type PublicWsServerMessage,
	type SocketLike,
	type WsPublicClient,
} from "@sapa-tv-ru/ws-client";
import {
	RouletteDisplay,
	type RouletteDisplayState,
	type RoulettePhase,
	type SpinInfo,
	type TrackItem,
} from "./roulette-display.svelte";

export type { RouletteDisplayState } from "./roulette-display.svelte";

const IDLE_AFTER_MS = 7_000;

export interface PublicRouletteStoreOptions {
	websocket?: new (_url: string) => SocketLike;
	idleAfterMs?: number;
}

export class PublicRouletteStore {
	private readonly display: RouletteDisplay;
	private readonly socketFactory?: new (
		_url: string,
	) => SocketLike;
	private ws: WsPublicClient | null = null;

	constructor(options: PublicRouletteStoreOptions = {}) {
		this.socketFactory = options.websocket;
		this.display = new RouletteDisplay({
			idleAfterMs: options.idleAfterMs ?? IDLE_AFTER_MS,
		});
	}

	get state(): RouletteDisplayState {
		return this.display.state;
	}

	get slots() {
		return this.display.slots;
	}

	get rarities() {
		return this.display.rarities;
	}

	get phase(): RoulettePhase {
		return this.display.phase;
	}

	get spin(): SpinInfo | null {
		return this.display.spin;
	}

	get track(): TrackItem[] {
		return this.display.track;
	}

	async start(): Promise<void> {
		const res = await wapi.getPublicRoulette();
		res.match(
			(data) => {
				this.display.reset();
				this.display.setSlots(data.slots);
				this.display.setRarities(data.rarities);
				this.connectSocket();
			},
			(err) => {
				if (err instanceof NetworkError || err instanceof TimeoutError) {
					this.display.setUnavailable("offline");
					return;
				}
				this.display.setUnavailable("request-failed");
			},
		);
	}

	stop(): void {
		this.display.stop();
		this.ws?.close();
		this.ws = null;
	}

	handleMessage(message: PublicWsServerMessage): void {
		this.display.handleMessage(message);
	}

	private connectSocket(): void {
		if (this.ws) return;
		this.ws = connectPublicWs({
			url: PUBLIC_WS_URL,
			onMessage: (message) => this.handleMessage(message),
			onState: (state) =>
				this.display.setConnection(
					state === "connected" ? "connected" : "disconnected",
				),
			socketFactory: this.socketFactory,
		});
	}
}
