import { afterEach, describe, expect, test } from "bun:test";
import api, { ApiError } from "./api";
import { ApiError as JoyApiError } from "@/joy/api";

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

describe("a refused request", () => {
  test("is one ApiError class, whichever module a caller imports it from", async () => {
    globalThis.fetch = (async () =>
      new Response('{"error":"No."}', { status: 403 })) as unknown as typeof fetch;
    const e = await api.get("/api/x").catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ApiError);
    expect(e).toBeInstanceOf(JoyApiError);
    expect((e as ApiError).status).toBe(403);
    expect((e as ApiError).message).toBe("No.");
  });
});
