import type {
	RouletteState,
	SpinInfo,
	TrackItem,
} from "./roulette-display.svelte";

export type RouletteStageView =
	| { kind: "idle" }
	| { kind: "denied"; title: string; body: string }
	| {
			kind: "spinning" | "completed" | "error";
			spin: SpinInfo;
			track: TrackItem[];
	  };

export interface RouletteView {
	stage: RouletteStageView;
	conn: {
		state: "connected" | "disconnected";
		label: string;
	};
	badge: {
		cls: "ok" | "bad" | "missing";
		label: string;
		visible: boolean;
	};
}

function spinStage(
	kind: "spinning" | "completed" | "error",
	spin: SpinInfo,
	track: TrackItem[],
): RouletteStageView {
	return { kind, spin, track };
}

export function rouletteView(state: RouletteState): RouletteView {
	switch (state.kind) {
		case "denied":
			return {
				stage: {
					kind: "denied",
					title: "Доступ запрещён",
					body: "Ошибка подключения виджета.",
				},
				conn: { state: "disconnected", label: "не авторизован" },
				badge:
					state.key === "missing"
						? { cls: "missing", label: "нет ключа", visible: true }
						: { cls: "bad", label: "ключ неверный", visible: true },
			};
		case "unavailable":
			return {
				stage: { kind: "idle" },
				conn:
					state.cause === "offline"
						? { state: "disconnected", label: "нет связи" }
						: { state: "disconnected", label: "" },
				badge:
					state.cause === "offline"
						? {
								cls: "bad",
								label: "нет связи с сервером",
								visible: true,
							}
						: { cls: "bad", label: "ошибка запроса", visible: true },
			};
		case "ready": {
			const conn =
				state.connection === "connected"
					? { state: "connected" as const, label: "подключено" }
					: state.connection === "disconnected"
						? { state: "disconnected" as const, label: "отключено" }
						: { state: "disconnected" as const, label: "" };
			const badge = {
				cls: "missing" as const,
				label: "",
				visible: false,
			};
			switch (state.spin.kind) {
				case "idle":
					return { stage: { kind: "idle" }, conn, badge };
				case "spinning":
					return {
						stage: spinStage("spinning", state.spin.spin, state.spin.track),
						conn,
						badge,
					};
				case "completed":
					return {
						stage: spinStage("completed", state.spin.spin, state.spin.track),
						conn,
						badge,
					};
				case "error":
					return {
						stage: spinStage("error", state.spin.spin, state.spin.track),
						conn,
						badge,
					};
			}
		}
	}
}
