import { Result, ResultAsync, err, ok } from "neverthrow";

export interface ApiConfig {
	baseUrl: string;
	timeoutMs?: number;
	credentials?: RequestCredentials;
	headers?: Record<string, string>;
}

export class TimeoutError extends Error {
	readonly name = "TimeoutError";
	constructor(readonly timeoutMs: number) {
		super(`Request timed out after ${timeoutMs}ms`);
	}
}

export class NetworkError extends Error {
	readonly name = "NetworkError";
	constructor(readonly cause: unknown) {
		super("Network request failed");
		this.cause = cause;
	}
}

export class ParseError extends Error {
	readonly name = "ParseError";
	constructor(readonly cause: unknown) {
		super("Failed to parse response JSON");
		this.cause = cause;
	}
}

export class RequestError extends Error {
	readonly name = "RequestError";
	constructor(readonly cause: unknown) {
		super("Failed to prepare request");
		this.cause = cause;
	}
}

export class HttpError<T = unknown> extends Error {
	readonly name = "HttpError";
	constructor(
		readonly status: number,
		readonly statusText: string,
		readonly data: T,
	) {
		super(`HTTP ${status} ${statusText}`);
	}
}

interface RequestParams {
	path: string;
	method: string;
	body?: unknown;
	query?: Record<string, string | number | boolean | undefined>;
	headers?: Record<string, string>;
}

export class HttpClient<SecurityDataType = unknown> {
	public baseUrl: string;
	private timeoutMs: number;
	private credentials: RequestCredentials;
	private defaultHeaders: Record<string, string>;

	constructor(config: ApiConfig) {
		this.baseUrl = config.baseUrl;
		this.timeoutMs = config.timeoutMs ?? 10000;
		this.credentials = config.credentials ?? "include";
		this.defaultHeaders = config.headers ?? {};
	}

	// TODO: Add retry logic for transient failures (5xx, network errors)
	// TODO: Add rate limit handling (429 with Retry-After header)
	protected async request<T, E>(
		params: RequestParams,
	): Promise<
		Result<
			T,
			E | HttpError<E> | TimeoutError | NetworkError | ParseError | RequestError
		>
	> {
		const { path, method, body, query, headers } = params;

		let url: URL;
		let headersInit: Record<string, string>;
		let requestBody: FormData | string | undefined;
		try {
			url = new URL(path.replace(/^\//, ""), this.baseUrl);

			if (query) {
				Object.entries(query).forEach(([key, value]) =>
					url.searchParams.append(key, String(value)),
				);
			}

			headersInit = {
				...this.defaultHeaders,
				...headers,
			};
			if (!(body instanceof FormData) && body) {
				headersInit["Content-Type"] = "application/json";
			}

			requestBody =
				body instanceof FormData
					? body
					: body
						? JSON.stringify(body)
						: undefined;
		} catch (cause) {
			return err(new RequestError(cause));
		}

		const controller = new AbortController();
		const timeoutId = setTimeout(() => controller.abort(), this.timeoutMs);

		const fetchOptions: RequestInit = {
			method,
			headers: headersInit,
			signal: controller.signal,
			credentials: this.credentials,
			body: requestBody,
		};

		try {
			const response = await fetch(url.toString(), fetchOptions);
			const responseBody = await this.readBody(response);

			if (!response.ok) {
				const data = responseBody.match(
					(raw) => parseJson(raw).unwrapOr(raw),
					() => null,
				);
				return err(
					new HttpError(response.status, response.statusText, data as E),
				);
			}

			if (response.status === 204) {
				return ok(null as T);
			}

			return responseBody.andThen(parseJson).map((data) => data as T);
		} catch (cause) {
			if (cause instanceof DOMException && cause.name === "AbortError") {
				return err(new TimeoutError(this.timeoutMs));
			}
			return err(new NetworkError(cause));
		} finally {
			clearTimeout(timeoutId);
		}
	}

	private async readBody(
		response: Response,
	): Promise<Result<string, ParseError>> {
		return ResultAsync.fromPromise(
			response.text(),
			(cause) => new ParseError(cause),
		);
	}
}

const parseJson = Result.fromThrowable(
	(raw: string) => JSON.parse(raw) as unknown,
	(err) => new ParseError(err),
);
