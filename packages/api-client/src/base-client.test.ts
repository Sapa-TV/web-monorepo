import { describe, expect, it } from "vitest";
import { HttpClient, RequestError } from "./base-client";

class TestClient extends HttpClient {
	get(path: string) {
		return this.request<unknown, unknown>({ path, method: "GET" });
	}

	post(body: unknown) {
		return this.request<unknown, unknown>({
			path: "/api/test",
			method: "POST",
			body,
		});
	}
}

describe("HttpClient.request", () => {
	it("returns RequestError for an invalid base URL", async () => {
		const client = new TestClient({ baseUrl: "" });
		const result = await client.get("/api/stream/status");

		expect(result.isErr()).toBe(true);
		expect(result._unsafeUnwrapErr()).toBeInstanceOf(RequestError);
	});

	it("returns RequestError for a body that cannot be serialized", async () => {
		const client = new TestClient({ baseUrl: "http://localhost" });
		const body: Record<string, unknown> = {};
		body.self = body;

		const result = await client.post(body);

		expect(result.isErr()).toBe(true);
		expect(result._unsafeUnwrapErr()).toBeInstanceOf(RequestError);
	});
});
