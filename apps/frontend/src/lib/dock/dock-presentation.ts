import { describeApiError } from "#lib/api-error-text";
import type { DequeueState, DockEvent, KeyState } from "./dock-store.svelte";

export interface KeyBadgeView {
	tone: "ok" | "missing" | "bad";
	label: string;
}

export interface DockEventView {
	time: string;
	text: string;
	cls: "start" | "complete" | "error";
}

const PLATFORM_NAMES: Record<number, string> = {
	1: "Twitch",
	2: "YouTube",
	3: "VKVL",
};

function platformSuffix(platform: number | null): string {
	if (platform === null) return "";
	return ` (${PLATFORM_NAMES[platform] ?? platform})`;
}

export function presentKeyBadge(state: KeyState): KeyBadgeView | null {
	switch (state) {
		case "unknown":
			return null;
		case "ok":
			return { tone: "ok", label: "ключ ок" };
		case "missing":
			return { tone: "missing", label: "нет ключа" };
		case "bad":
			return { tone: "bad", label: "ключ неверный" };
	}
}

export function presentDequeueState(state: DequeueState): string {
	switch (state.kind) {
		case "initial":
			return "Крутить";
		case "spinning":
			return "Крутится...";
		case "empty":
			return "Крутить: очередь пуста";
		case "next":
			return `Крутить для: ${state.user}${platformSuffix(state.platform)}`;
	}
}

function eventText(event: DockEvent): string {
	switch (event.kind) {
		case "dequeue":
			return `🎰 ${event.slotName} → #${event.entryId} (${event.userName})`;
		case "dequeue-failed":
			return `❌ Dequeue: ${describeApiError(event.error)}`;
		case "complete":
			return `✔ #${event.entryId} завершён`;
		case "complete-failed":
			return `❌ Complete #${event.entryId}: ${describeApiError(event.error)}`;
		case "cancel":
			return `✕ #${event.entryId} отменён`;
		case "cancel-failed":
			return `❌ Cancel #${event.entryId}: ${describeApiError(event.error)}`;
		case "enqueue":
			return `➕ ${event.name} добавлен`;
		case "enqueue-failed":
			return `❌ Ошибка ${describeApiError(event.error)}`;
		case "spin-started":
			return `🎰 #${event.entryId} — ${event.userName}: ${event.slotName}`;
		case "spin-completed":
			return `✔ #${event.entryId} завершён`;
		case "spin-error":
			return `⚠ #${event.entryId} таймаут`;
		case "rule-triggered":
			return `⚙ Правило «${event.ruleName}» для ${event.userName}`;
		case "action-finished":
			return event.succeeded
				? `✔ Действие #${event.actionId} выполнено`
				: `❌ Действие #${event.actionId}: ${event.error}`;
	}
}

function eventClass(event: DockEvent): DockEventView["cls"] {
	switch (event.kind) {
		case "dequeue":
		case "spin-started":
		case "rule-triggered":
			return "start";
		case "action-finished":
			return event.succeeded ? "complete" : "error";
		case "complete":
		case "enqueue":
		case "spin-completed":
			return "complete";
		case "dequeue-failed":
		case "complete-failed":
		case "cancel":
		case "cancel-failed":
		case "enqueue-failed":
		case "spin-error":
			return "error";
	}
}

export function presentDockEvent(event: DockEvent): DockEventView {
	return {
		time: new Date(event.at).toLocaleTimeString(),
		text: eventText(event),
		cls: eventClass(event),
	};
}

export function presentDockEvents(
	events: readonly DockEvent[],
): DockEventView[] {
	return events.map(presentDockEvent);
}
