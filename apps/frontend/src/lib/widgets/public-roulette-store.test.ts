import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { errAsync, okAsync } from "neverthrow";
import { HttpError, NetworkError, TimeoutError } from "@sapa-tv-ru/api-client";

vi.mock("#lib/api", () => ({
	PUBLIC_WS_URL: "ws://test/wapi/public/ws",
	wapi: {
		getPublicRoulette: vi.fn(),
		list: vi.fn(),
		complete: vi.fn(),
		listSlots: vi.fn(),
		listRarities: vi.fn(),
	},
}));

import { wapi } from "#lib/api";
import type { PublicWsServerMessage } from "@sapa-tv-ru/ws-client";
import { PublicRouletteStore } from "./public-roulette-store.svelte";
import { TRACK_LENGTH, TRACK_WIN_INDEX } from "./roulette-display.svelte";

type MockedWapi = {
	getPublicRoulette: ReturnType<typeof vi.fn>;
	list: ReturnType<typeof vi.fn>;
	complete: ReturnType<typeof vi.fn>;
	listSlots: ReturnType<typeof vi.fn>;
	listRarities: ReturnType<typeof vi.fn>;
};

const mocked = wapi as unknown as MockedWapi;

class FakeWebSocket {
	static instances: FakeWebSocket[] = [];

	onopen: () => void = () => {};
	onclose: () => void = () => {};
	onerror: () => void = () => {};
	onmessage: (_e: { data: string }) => void = () => {};
	sent: string[] = [];

	constructor(_url: string) {
		FakeWebSocket.instances.push(this);
	}

	send(data: string) {
		this.sent.push(data);
	}

	close() {
		this.onclose();
	}

	open() {
		this.onopen();
	}

	emit(msg: PublicWsServerMessage) {
		this.onmessage({ data: JSON.stringify(msg) });
	}
}

function lastSocket(): FakeWebSocket {
	const socket = FakeWebSocket.instances.at(-1);
	expect(socket).toBeDefined();
	return socket as FakeWebSocket;
}

const catalog = {
	slots: [
		{ id: 1, name: "Обычное", rarity_id: 1, weight: 9 },
		{ id: 2, name: "Джекпот", rarity_id: 2, weight: 1 },
	],
	rarities: [
		{ id: 1, image: "common.png", color: "#fff" },
		{ id: 2, image: "legendary.png", color: "#ffd700" },
	],
};

const started: PublicWsServerMessage = {
	type: "spin_started",
	entry_id: 7,
	slot_id: 2,
	slot_name: "Джекпот",
	slot_rarity: "legendary",
	user_name: "viewer",
};

describe("PublicRouletteStore", () => {
	beforeEach(() => {
		vi.useFakeTimers();
		FakeWebSocket.instances = [];
		mocked.getPublicRoulette.mockReset();
		mocked.list.mockReset();
		mocked.complete.mockReset();
		mocked.listSlots.mockReset();
		mocked.listRarities.mockReset();
		mocked.getPublicRoulette.mockReturnValue(okAsync(catalog));
	});

	afterEach(() => {
		vi.useRealTimers();
	});

	function createStore() {
		return new PublicRouletteStore({
			websocket: FakeWebSocket,
			idleAfterMs: 4_000,
		});
	}

	async function startConnected() {
		const store = createStore();
		await store.start();
		lastSocket().open();
		return store;
	}

	it("loads public catalog and connects without auth or private api calls", async () => {
		const store = await startConnected();

		expect(store.slots).toEqual(catalog.slots);
		expect(store.rarities).toEqual(catalog.rarities);
		expect(lastSocket().sent).toEqual([]);
		expect(mocked.list).not.toHaveBeenCalled();
		expect(mocked.listSlots).not.toHaveBeenCalled();
		expect(mocked.listRarities).not.toHaveBeenCalled();
		expect(store.state).toEqual({
			kind: "ready",
			connection: "connected",
			spin: { kind: "idle" },
		});
	});

	it("bootstrap failures mark the overlay unavailable", async () => {
		mocked.getPublicRoulette.mockReturnValue(
			errAsync(new NetworkError(new Error("down"))),
		);
		const offline = createStore();
		await offline.start();
		expect(offline.state).toEqual({
			kind: "unavailable",
			cause: "offline",
		});

		mocked.getPublicRoulette.mockReturnValue(errAsync(new TimeoutError(1)));
		const timeout = createStore();
		await timeout.start();
		expect(timeout.state).toEqual({
			kind: "unavailable",
			cause: "offline",
		});

		mocked.getPublicRoulette.mockReturnValue(
			errAsync(new HttpError(500, "Server Error", null)),
		);
		const failed = createStore();
		await failed.start();
		expect(failed.state).toEqual({
			kind: "unavailable",
			cause: "request-failed",
		});
		expect(FakeWebSocket.instances.length).toBe(0);
	});

	it("renders public spin events and never auto-completes", async () => {
		const store = await startConnected();
		lastSocket().emit(started);

		expect(store.phase).toBe("spinning");
		expect(store.track.length).toBe(TRACK_LENGTH);
		expect(store.track[TRACK_WIN_INDEX].slot_id).toBe(2);

		await vi.advanceTimersByTimeAsync(60_000);
		expect(store.phase).toBe("spinning");
		expect(mocked.complete).not.toHaveBeenCalled();
	});

	it("completes and errors only when matching events arrive", async () => {
		const store = await startConnected();
		lastSocket().emit(started);
		lastSocket().emit({ type: "spin_completed", entry_id: 999 });
		expect(store.phase).toBe("spinning");

		lastSocket().emit({ type: "spin_error", entry_id: 7 });
		expect(store.phase).toBe("error");
		await vi.advanceTimersByTimeAsync(4_000);
		expect(store.phase).toBe("idle");

		lastSocket().emit(started);
		lastSocket().emit({ type: "spin_completed", entry_id: 7 });
		expect(store.phase).toBe("completed");
		await vi.advanceTimersByTimeAsync(4_000);
		expect(store.phase).toBe("idle");
	});

	it("stop closes the public socket and ignores pending visual timers", async () => {
		const store = await startConnected();
		lastSocket().emit(started);

		store.stop();
		await vi.advanceTimersByTimeAsync(60_000);

		expect(store.phase).toBe("spinning");
		expect(mocked.complete).not.toHaveBeenCalled();
	});
});
