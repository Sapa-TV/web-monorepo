import { api } from "#lib/api";

export type StreamPhase = "unknown" | "online" | "offline";

export const STREAM_STATUS_POLL_MS = 10_000;

export function streamPhaseFrom(online: boolean): StreamPhase {
	return online ? "online" : "offline";
}

export interface StreamStatusStoreOptions {
	pollIntervalMs?: number;
}

export class StreamStatusStore {
	phase = $state<StreamPhase>("unknown");

	private readonly pollIntervalMs: number;
	private timer: ReturnType<typeof setInterval> | undefined;

	constructor(options: StreamStatusStoreOptions = {}) {
		this.pollIntervalMs = options.pollIntervalMs ?? STREAM_STATUS_POLL_MS;
	}

	start(): void {
		if (this.timer !== undefined) return;
		void this.refresh();
		this.timer = setInterval(() => void this.refresh(), this.pollIntervalMs);
	}

	stop(): void {
		clearInterval(this.timer);
		this.timer = undefined;
	}

	async refresh(): Promise<void> {
		const result = await api.getStreamStatus();
		result.match(
			(body) => {
				this.phase = streamPhaseFrom(body.online);
			},
			() => {},
		);
	}
}
