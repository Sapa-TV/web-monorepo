import { beforeEach, afterEach, describe, expect, it, vi } from "vitest";
import { errAsync, ok, okAsync, type Result } from "neverthrow";
import { HttpError } from "@sapa-tv-ru/api-client";

vi.mock("#lib/api", () => ({
	WS_URL: "ws://test/wapi/ws",
	wapi: {
		list: vi.fn(),
		stats: vi.fn(),
		dequeueNext: vi.fn(),
		complete: vi.fn(),
		cancel: vi.fn(),
		enqueueAnonymous: vi.fn(),
	},
}));

import { wapi } from "#lib/api";
import { ApiErrorKind } from "#lib/internal/api-error";
import { DockStore } from "./dock-store.svelte";
import type { WsServerMessage } from "@sapa-tv-ru/ws-client";

type MockedWapi = {
	list: ReturnType<typeof vi.fn>;
	stats: ReturnType<typeof vi.fn>;
	dequeueNext: ReturnType<typeof vi.fn>;
	complete: ReturnType<typeof vi.fn>;
	cancel: ReturnType<typeof vi.fn>;
	enqueueAnonymous: ReturnType<typeof vi.fn>;
};

type QueueEntryMessage = Extract<WsServerMessage, { type: "queue_entry" }>;
type QueueEntryData = QueueEntryMessage["entry"];

const mocked = wapi as unknown as MockedWapi;

function entry(overrides: Partial<QueueEntryData> = {}): QueueEntryData {
	return {
		id: 1,
		user_id: 42,
		user_name: "viewer",
		platform: null,
		status: "Pending",
		slot_name: null,
		result_slot_id: null,
		created_at: "2026-01-01T00:00:00Z",
		updated_at: "2026-01-01T00:00:00Z",
		...overrides,
	};
}

function queueEntryMessage(
	overrides: Partial<QueueEntryData> = {},
	revision = 1,
	spin: QueueEntryMessage["spin"] = null,
): QueueEntryMessage {
	return {
		type: "queue_entry",
		entry: entry(overrides),
		spin,
		revision,
	};
}

class FakeWebSocket {
	static instances: FakeWebSocket[] = [];

	url: string;
	onopen: () => void = () => {};
	onclose: () => void = () => {};
	onerror: () => void = () => {};
	onmessage: (_e: { data: string }) => void = () => {};
	sent: string[] = [];
	closedCount = 0;

	constructor(url: string) {
		this.url = url;
		FakeWebSocket.instances.push(this);
	}

	send(data: string) {
		this.sent.push(data);
	}

	close() {
		this.closedCount += 1;
		this.onclose();
	}

	open() {
		this.onopen();
	}

	emit(msg: WsServerMessage) {
		this.onmessage({ data: JSON.stringify(msg) });
	}
}

function lastSocket(): FakeWebSocket {
	const socket = FakeWebSocket.instances.at(-1);
	expect(socket).toBeDefined();
	return socket as FakeWebSocket;
}

describe("DockStore", () => {
	beforeEach(() => {
		vi.useFakeTimers();
		FakeWebSocket.instances = [];
		mocked.list.mockReset();
		mocked.stats.mockReset();
		mocked.dequeueNext.mockReset();
		mocked.complete.mockReset();
		mocked.cancel.mockReset();
		mocked.enqueueAnonymous.mockReset();

		mocked.stats.mockReturnValue(
			okAsync({
				pending: 2,
				error: 1,
				spinning: 0,
				completed: 5,
				cancelled: 0,
			}),
		);
		mocked.list.mockReturnValue(okAsync({ entries: [], revision: 0 }));
	});

	afterEach(() => {
		vi.useRealTimers();
	});

	function createStore() {
		return new DockStore("key-1", { websocket: FakeWebSocket });
	}

	it("loadAll fills entries and derived lists", async () => {
		mocked.list.mockReturnValue(
			okAsync({
				entries: [
					entry({ id: 1, status: "Pending" }),
					entry({ id: 2, status: "Completed", slot_name: "slot-2" }),
				],
				revision: 3,
			}),
		);

		const store = createStore();
		await store.loadAll();

		expect(store.entries.length).toBe(2);
		expect(store.active.map((e) => e.id)).toEqual([1]);
		expect(store.done.map((e) => e.id)).toEqual([2]);
		expect(store.keyState).toBe("ok");
		expect(store.dequeueState).toEqual({
			kind: "next",
			user: "viewer",
			platform: null,
		});
	});

	it("loadAll reports spinning while someone is spinning", async () => {
		mocked.list.mockReturnValue(
			okAsync({
				entries: [
					entry({ id: 1, status: "Pending" }),
					entry({ id: 3, status: "Spinning", user_name: "spinner" }),
				],
				revision: 1,
			}),
		);

		const store = createStore();
		await store.loadAll();

		expect(store.active.length).toBe(2);
		expect(store.dequeueState).toEqual({ kind: "spinning" });
	});

	it("loadAll unauthorized marks the key bad when key present", async () => {
		mocked.list.mockReturnValue(
			errAsync(new HttpError(401, "Unauthorized", null)),
		);

		const store = createStore();
		await store.loadAll();

		expect(store.keyState).toBe("bad");
	});

	it("dequeueNext logs a start event without reloading the queue", async () => {
		mocked.dequeueNext.mockReturnValue(
			okAsync({
				entry: entry({ id: 7, status: "Spinning" }),
				slot: { id: 1, name: "slot-7", rarity_id: 1, weight: 1, action: "" },
			}),
		);

		const store = createStore();
		await store.loadAll();
		mocked.list.mockClear();
		await store.dequeueNext();

		expect(store.events[0]).toMatchObject({
			kind: "dequeue",
			entryId: 7,
			userName: "viewer",
			slotName: "slot-7",
		});
		expect(mocked.list).not.toHaveBeenCalled();
	});

	it("enqueue rejects empty names without calling api", async () => {
		const store = createStore();

		const added = await store.enqueue("   ");

		expect(added).toBe(false);
		expect(mocked.enqueueAnonymous).not.toHaveBeenCalled();
	});

	it("enqueue trims, reports success and clears via returned flag", async () => {
		mocked.enqueueAnonymous.mockReturnValue(okAsync({ id: 9 }));

		const store = createStore();
		const added = await store.enqueue("  viewer  ");

		expect(added).toBe(true);
		expect(mocked.enqueueAnonymous).toHaveBeenCalledWith(
			{ name: "viewer" },
			{ headers: { Authorization: "Bearer key-1" } },
		);
		expect(store.events[0]).toMatchObject({ kind: "enqueue", name: "viewer" });
	});

	it("enqueue failure keeps the flag false and logs an error event", async () => {
		mocked.enqueueAnonymous.mockReturnValue(
			errAsync(new HttpError(409, "Conflict", null)),
		);

		const store = createStore();
		const added = await store.enqueue("dup");

		expect(added).toBe(false);
		expect(store.events[0]).toMatchObject({
			kind: "enqueue-failed",
			error: { kind: ApiErrorKind.Conflict },
		});
	});

	async function startStore(store: DockStore) {
		store.start();
		await vi.advanceTimersByTimeAsync(0);
	}

	it("socket handshake sends auth with dock role", async () => {
		const store = createStore();
		await startStore(store);

		const socket = lastSocket();
		socket.open();

		expect(store.connState).toBe("connected");
		expect(socket.sent).toHaveLength(1);
		expect(JSON.parse(socket.sent[0])).toEqual({
			type: "auth",
			token: "key-1",
			role: "dock",
		});
	});

	it("does not poll the queue on a timer", async () => {
		const store = createStore();
		await startStore(store);
		expect(mocked.list).toHaveBeenCalledTimes(1);

		await vi.advanceTimersByTimeAsync(60_000);
		expect(mocked.list).toHaveBeenCalledTimes(1);
	});

	it("auth_ok resynchronizes the queue snapshot", async () => {
		const store = createStore();
		await startStore(store);
		expect(mocked.list).toHaveBeenCalledTimes(1);

		lastSocket().emit({ type: "auth_ok" });
		await vi.advanceTimersByTimeAsync(0);
		expect(mocked.list).toHaveBeenCalledTimes(2);
	});

	it("presence message toggles widget and overlay online flags", async () => {
		const store = createStore();
		await startStore(store);
		lastSocket().open();

		lastSocket().emit({
			type: "presence",
			dock: true,
			widget_count: 2,
			overlay_count: 0,
		});
		expect(store.widgetOnline).toBe(true);
		expect(store.overlayOnline).toBe(false);

		lastSocket().emit({
			type: "presence",
			dock: true,
			widget_count: 0,
			overlay_count: 1,
		});
		expect(store.widgetOnline).toBe(false);
		expect(store.overlayOnline).toBe(true);
	});

	it("presence is advisory and does not block dequeue calls", async () => {
		mocked.dequeueNext.mockReturnValue(
			okAsync({
				entry: entry({ id: 5, status: "Spinning" }),
				slot: { id: 1, name: "slot-5", rarity_id: 1, weight: 1, action: "" },
			}),
		);

		const store = createStore();
		await startStore(store);
		lastSocket().open();
		lastSocket().emit({
			type: "presence",
			dock: true,
			widget_count: 0,
			overlay_count: 0,
		});

		await store.dequeueNext();

		expect(mocked.dequeueNext).toHaveBeenCalledTimes(1);
	});

	it("queue entries update from the stream and stale revisions are ignored", async () => {
		mocked.list.mockReturnValue(
			okAsync({ entries: [entry({ id: 4, status: "Pending" })], revision: 5 }),
		);
		const store = createStore();
		await startStore(store);
		mocked.list.mockClear();

		lastSocket().emit(
			queueEntryMessage({ id: 4, status: "Spinning" }, 4, {
				slot_id: 1,
				slot_name: "old",
				slot_rarity: "common",
			}),
		);
		expect(store.entries[0]?.status).toBe("Pending");

		lastSocket().emit(
			queueEntryMessage({ id: 4, status: "Spinning" }, 6, {
				slot_id: 1,
				slot_name: "s",
				slot_rarity: "common",
			}),
		);
		expect(store.entries[0]?.status).toBe("Spinning");
		expect(store.events[0]).toMatchObject({
			kind: "spin-started",
			entryId: 4,
			userName: "viewer",
			slotName: "s",
		});

		lastSocket().emit(
			queueEntryMessage({ id: 4, status: "Completed", slot_name: "s" }, 7),
		);
		expect(store.entries[0]?.status).toBe("Completed");
		expect(store.events[0]).toMatchObject({
			kind: "spin-completed",
			entryId: 4,
		});
		expect(mocked.list).not.toHaveBeenCalled();
	});

	it("buffers stream events while the snapshot is loading", async () => {
		const listPromise =
			Promise.withResolvers<
				Result<{ entries: QueueEntryData[]; revision: number }, HttpError>
			>();
		mocked.list.mockReturnValueOnce(listPromise.promise);
		const store = createStore();
		store.start();
		await vi.advanceTimersByTimeAsync(0);

		lastSocket().emit(
			queueEntryMessage({ id: 4, status: "Spinning" }, 2, {
				slot_id: 1,
				slot_name: "s",
				slot_rarity: "common",
			}),
		);
		expect(store.entries).toEqual([]);

		listPromise.resolve(
			ok({
				entries: [entry({ id: 4, status: "Pending" })],
				revision: 1,
			}),
		);
		await vi.advanceTimersByTimeAsync(0);

		expect(store.entries[0]?.status).toBe("Spinning");
		expect(store.events[0]).toMatchObject({ kind: "spin-started", entryId: 4 });
	});

	it("queue_purged removes entries by id and revision", async () => {
		mocked.list.mockReturnValue(
			okAsync({
				entries: [
					entry({ id: 1, status: "Completed" }),
					entry({ id: 2, status: "Pending" }),
				],
				revision: 2,
			}),
		);
		const store = createStore();
		await startStore(store);

		lastSocket().emit({ type: "queue_purged", entry_ids: [1], revision: 2 });
		expect(store.entries.map((e) => e.id)).toEqual([1, 2]);

		lastSocket().emit({ type: "queue_purged", entry_ids: [1], revision: 3 });
		expect(store.entries.map((e) => e.id)).toEqual([2]);
	});

	it("logs rule and action events and ignores platform events", async () => {
		const store = createStore();
		await startStore(store);

		lastSocket().emit({
			type: "rule_triggered",
			rule_id: 3,
			rule_name: "spin",
			action_id: 4,
			platform: 1,
			user_name: "viewer",
		});
		lastSocket().emit({
			type: "action_finished",
			action_id: 4,
			platform: 1,
			event_id: "msg-1",
			outcome: { status: "failed", error: "boom" },
		});
		lastSocket().emit({
			type: "platform_event",
			platform: 1,
			event_id: "msg-2",
			event: { kind: "chat_message", user_name: "viewer", text: "hello" },
		});

		expect(store.events).toHaveLength(2);
		expect(store.events[0]).toMatchObject({
			kind: "action-finished",
			actionId: 4,
			succeeded: false,
			error: "boom",
		});
		expect(store.events[1]).toMatchObject({
			kind: "rule-triggered",
			ruleId: 3,
			ruleName: "spin",
			userName: "viewer",
		});
	});

	it("reconnects with backoff and stops after auth_err", async () => {
		const store = createStore();
		store.start();
		const first = lastSocket();
		first.open();
		first.close();

		await vi.advanceTimersByTimeAsync(999);
		expect(FakeWebSocket.instances.length).toBe(1);

		await vi.advanceTimersByTimeAsync(1);
		expect(FakeWebSocket.instances.length).toBe(2);

		const second = lastSocket();
		second.open();
		second.emit({ type: "auth_err" });
		expect(store.keyState).toBe("bad");
		expect(store.connState).toBe("disconnected");

		second.close();
		await vi.advanceTimersByTimeAsync(60_000);
		expect(FakeWebSocket.instances.length).toBe(2);
	});

	it("stop closes the socket and prevents reconnects", async () => {
		const store = createStore();
		await startStore(store);
		const socket = lastSocket();
		socket.open();

		store.stop();
		expect(socket.closedCount).toBe(1);
		expect(store.connState).toBe("disconnected");

		await vi.advanceTimersByTimeAsync(60_000);
		expect(FakeWebSocket.instances.length).toBe(1);
	});
});
