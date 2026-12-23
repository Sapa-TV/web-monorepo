import { describe, expect, it } from "vitest";
import { ApiError, ApiErrorKind } from "#lib/internal/api-error";
import {
	presentDequeueState,
	presentDockEvent,
	presentDockEvents,
	presentKeyBadge,
} from "./dock-presentation";
import type { DockEvent, DockEventPayload } from "./dock-store.svelte";

const at = new Date(2026, 0, 2, 3, 4, 5).getTime();
const time = new Date(at).toLocaleTimeString();

function event(payload: DockEventPayload): DockEvent {
	return { at, ...payload };
}

const conflict = new ApiError(ApiErrorKind.Conflict);
const conflictText = "❌ Ошибка Такая запись уже существует.";

describe("presentKeyBadge", () => {
	it.each([
		["unknown", null],
		["ok", { tone: "ok", label: "ключ ок" }],
		["missing", { tone: "missing", label: "нет ключа" }],
		["bad", { tone: "bad", label: "ключ неверный" }],
	] as const)("maps %s key state", (state, expected) => {
		expect(presentKeyBadge(state)).toEqual(expected);
	});
});

describe("presentDequeueState", () => {
	it.each([
		[{ kind: "initial" }, "Крутить"],
		[{ kind: "spinning" }, "Крутится..."],
		[{ kind: "empty" }, "Крутить: очередь пуста"],
		[{ kind: "next", user: "viewer", platform: null }, "Крутить для: viewer"],
		[
			{ kind: "next", user: "viewer", platform: 1 },
			"Крутить для: viewer (Twitch)",
		],
		[
			{ kind: "next", user: "viewer", platform: 2 },
			"Крутить для: viewer (YouTube)",
		],
		[
			{ kind: "next", user: "viewer", platform: 3 },
			"Крутить для: viewer (VKVL)",
		],
		[
			{ kind: "next", user: "viewer", platform: 99 },
			"Крутить для: viewer (99)",
		],
	] as const)("formats %o", (state, expected) => {
		expect(presentDequeueState(state)).toBe(expected);
	});
});

describe("presentDockEvent", () => {
	it.each([
		[
			event({
				kind: "dequeue",
				entryId: 7,
				userName: "viewer",
				slotName: "Джекпот",
			}),
			{ time, cls: "start", text: "🎰 Джекпот → #7 (viewer)" },
		],
		[
			event({ kind: "dequeue-failed", error: conflict }),
			{
				time,
				cls: "error",
				text: "❌ Dequeue: Такая запись уже существует.",
			},
		],
		[
			event({ kind: "complete", entryId: 7 }),
			{ time, cls: "complete", text: "✔ #7 завершён" },
		],
		[
			event({ kind: "complete-failed", entryId: 7, error: conflict }),
			{
				time,
				cls: "error",
				text: "❌ Complete #7: Такая запись уже существует.",
			},
		],
		[
			event({ kind: "cancel", entryId: 7 }),
			{ time, cls: "error", text: "✕ #7 отменён" },
		],
		[
			event({ kind: "cancel-failed", entryId: 7, error: conflict }),
			{
				time,
				cls: "error",
				text: "❌ Cancel #7: Такая запись уже существует.",
			},
		],
		[
			event({ kind: "enqueue", name: "viewer" }),
			{ time, cls: "complete", text: "➕ viewer добавлен" },
		],
		[
			event({ kind: "enqueue-failed", error: conflict }),
			{ time, cls: "error", text: conflictText },
		],
		[
			event({
				kind: "spin-started",
				entryId: 4,
				userName: "u",
				slotName: "s",
			}),
			{ time, cls: "start", text: "🎰 #4 — u: s" },
		],
		[
			event({ kind: "spin-completed", entryId: 4 }),
			{ time, cls: "complete", text: "✔ #4 завершён" },
		],
		[
			event({ kind: "spin-error", entryId: 4 }),
			{ time, cls: "error", text: "⚠ #4 таймаут" },
		],
	])("presents event %#", (payload, expected) => {
		expect(presentDockEvent(payload)).toEqual(expected);
	});

	it("presents events in input order", () => {
		const events = [
			event({ kind: "complete", entryId: 2 }),
			event({ kind: "complete", entryId: 1 }),
		];
		expect(presentDockEvents(events).map((e) => e.text)).toEqual([
			"✔ #2 завершён",
			"✔ #1 завершён",
		]);
	});

	it("presents rule-triggered events", () => {
		expect(
			presentDockEvent(
				event({
					kind: "rule-triggered",
					ruleId: 3,
					ruleName: "spin",
					userName: "viewer",
				}),
			),
		).toEqual({
			time,
			cls: "start",
			text: "⚙ Правило «spin» для viewer",
		});
	});

	it("presents action-finished success and failure events", () => {
		expect(
			presentDockEvent(
				event({
					kind: "action-finished",
					actionId: 4,
					succeeded: true,
					error: undefined,
				}),
			),
		).toEqual({
			time,
			cls: "complete",
			text: "✔ Действие #4 выполнено",
		});
		expect(
			presentDockEvent(
				event({
					kind: "action-finished",
					actionId: 4,
					succeeded: false,
					error: "boom",
				}),
			),
		).toEqual({
			time,
			cls: "error",
			text: "❌ Действие #4: boom",
		});
	});
});
