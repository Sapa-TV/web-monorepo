import { describe, expect, it } from "vitest";
import { rouletteView } from "./roulette-presentation";
import type {
	RouletteConnection,
	RouletteState,
	SpinInfo,
	SpinState,
	TrackItem,
} from "./roulette-display.svelte";

const spin: SpinInfo = {
	entry_id: 7,
	user_name: "viewer",
	slot_id: 2,
	slot_name: "Джекпот",
	slot_rarity: "legendary",
};

const track: TrackItem[] = [
	{ key: 0, slot_id: 1, name: "Обычное", rarity_id: 1 },
	{ key: 1, slot_id: 2, name: "Джекпот", rarity_id: 2 },
];

function readyState(
	connection: RouletteConnection,
	spinState: SpinState = { kind: "idle" },
): RouletteState {
	return { kind: "ready", connection, spin: spinState };
}

describe("rouletteView", () => {
	it("maps missing key denial", () => {
		expect(rouletteView({ kind: "denied", key: "missing" })).toEqual({
			stage: {
				kind: "denied",
				title: "Доступ запрещён",
				body: "Ошибка подключения виджета.",
			},
			conn: { state: "disconnected", label: "не авторизован" },
			badge: { cls: "missing", label: "нет ключа", visible: true },
		});
	});

	it("maps invalid key denial", () => {
		expect(rouletteView({ kind: "denied", key: "invalid" })).toEqual({
			stage: {
				kind: "denied",
				title: "Доступ запрещён",
				body: "Ошибка подключения виджета.",
			},
			conn: { state: "disconnected", label: "не авторизован" },
			badge: { cls: "bad", label: "ключ неверный", visible: true },
		});
	});

	it("maps offline unavailability", () => {
		expect(rouletteView({ kind: "unavailable", cause: "offline" })).toEqual({
			stage: { kind: "idle" },
			conn: { state: "disconnected", label: "нет связи" },
			badge: { cls: "bad", label: "нет связи с сервером", visible: true },
		});
	});

	it("maps request failure unavailability", () => {
		expect(
			rouletteView({ kind: "unavailable", cause: "request-failed" }),
		).toEqual({
			stage: { kind: "idle" },
			conn: { state: "disconnected", label: "" },
			badge: { cls: "bad", label: "ошибка запроса", visible: true },
		});
	});

	it.each([
		["idle", { state: "disconnected", label: "" }],
		["connected", { state: "connected", label: "подключено" }],
		["disconnected", { state: "disconnected", label: "отключено" }],
	] as const)("maps ready connection %s", (connection, conn) => {
		expect(rouletteView(readyState(connection))).toEqual({
			stage: { kind: "idle" },
			conn,
			badge: { cls: "missing", label: "", visible: false },
		});
	});

	it.each(["spinning", "completed", "error"] as const)(
		"maps ready %s spin stage",
		(kind) => {
			expect(
				rouletteView(readyState("connected", { kind, spin, track })),
			).toEqual({
				stage: { kind, spin, track },
				conn: { state: "connected", label: "подключено" },
				badge: { cls: "missing", label: "", visible: false },
			});
		},
	);
});
