import type {
	PublicWsServerMessage,
	WsAuthRole,
	WsClientMessage,
	WsServerMessage,
} from "./generated/protocol";

export type {
	PublicWsServerMessage,
	WsAuthRole,
	WsClientMessage,
	WsServerMessage,
} from "./generated/protocol";

export type WsRole = WsAuthRole;

export interface SocketLike {
	send(data: string): void;
	close(): void;
	onopen: () => void;
	onclose: () => void;
	onerror: () => void;
	onmessage: (e: { data: string }) => void;
}

export type WsState = "connected" | "disconnected";

interface WsTransportOptions<TMessage> {
	url: string;
	onMessage: (message: TMessage) => void;
	onState?: (state: WsState) => void;
	socketFactory?: new (url: string) => SocketLike;
	retryBaseMs?: number;
	retryMaxMs?: number;
}

export interface WsPrivateClientOptions
	extends WsTransportOptions<WsServerMessage> {
	token: string;
	role: WsRole;
	onAuthError?: () => void;
}

export type WsPublicClientOptions = WsTransportOptions<PublicWsServerMessage>;

export interface WsClient {
	send(message: WsClientMessage): void;
	close(): void;
}

export interface WsPublicClient {
	close(): void;
}

interface AuthHandshake {
	token: string;
	role: WsRole;
	onAuthError?: () => void;
}

interface TransportOptions extends WsTransportOptions<{ type: string }> {
	auth?: AuthHandshake;
}

const DEFAULT_RETRY_BASE_MS = 1_000;
const DEFAULT_RETRY_MAX_MS = 15_000;

function connectTransport(options: TransportOptions): {
	sendRaw: (message: unknown) => void;
	close: () => void;
} {
	const factory =
		options.socketFactory ??
		(globalThis.WebSocket as unknown as new (
			url: string,
		) => SocketLike);
	const retryBaseMs = options.retryBaseMs ?? DEFAULT_RETRY_BASE_MS;
	const retryMaxMs = options.retryMaxMs ?? DEFAULT_RETRY_MAX_MS;
	let retryMs = retryBaseMs;
	let socket: SocketLike | null = null;
	let rejected = false;
	let closed = false;

	const connect = (): void => {
		if (closed || rejected) return;
		const ws = new factory(options.url);
		socket = ws;
		ws.onopen = () => {
			options.onState?.("connected");
			if (options.auth) {
				ws.send(
					JSON.stringify({
						type: "auth",
						token: options.auth.token,
						role: options.auth.role,
					}),
				);
			} else {
				retryMs = retryBaseMs;
			}
		};
		ws.onmessage = (e) => {
			let parsed: { type: string };
			try {
				parsed = JSON.parse(e.data) as { type: string };
			} catch {
				console.warn("ws-client: malformed message dropped");
				return;
			}
			if (options.auth) {
				if (parsed.type === "auth_ok") retryMs = retryBaseMs;
				if (parsed.type === "auth_err") {
					rejected = true;
					options.onMessage(parsed);
					options.auth.onAuthError?.();
					return;
				}
			}
			options.onMessage(parsed);
		};
		ws.onclose = () => {
			socket = null;
			options.onState?.("disconnected");
			if (!closed && !rejected) {
				setTimeout(connect, retryMs);
				retryMs = Math.min(retryMs * 2, retryMaxMs);
			}
		};
		ws.onerror = () => ws.close();
	};

	connect();

	return {
		sendRaw: (message) => {
			socket?.send(JSON.stringify(message));
		},
		close: () => {
			closed = true;
			if (socket) {
				const target = socket;
				target.onclose = () => {};
				target.close();
				socket = null;
			}
		},
	};
}

export function connectWs(options: WsPrivateClientOptions): WsClient {
	const transport = connectTransport({
		url: options.url,
		onMessage: (message) => options.onMessage(message as WsServerMessage),
		onState: options.onState,
		socketFactory: options.socketFactory,
		retryBaseMs: options.retryBaseMs,
		retryMaxMs: options.retryMaxMs,
		auth: {
			token: options.token,
			role: options.role,
			onAuthError: options.onAuthError,
		},
	});
	return {
		send: (message) => transport.sendRaw(message),
		close: transport.close,
	};
}

export function connectPublicWs(
	options: WsPublicClientOptions,
): WsPublicClient {
	const transport = connectTransport({
		url: options.url,
		onMessage: (message) => options.onMessage(message as PublicWsServerMessage),
		onState: options.onState,
		socketFactory: options.socketFactory,
		retryBaseMs: options.retryBaseMs,
		retryMaxMs: options.retryMaxMs,
	});
	return {
		close: transport.close,
	};
}
