import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { ingestApi, movesApi } from "./api";

const originalFetch = globalThis.fetch;

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("token", "v4.local.old-token");
});

afterEach(() => {
  globalThis.fetch = originalFetch;
  localStorage.clear();
});

describe("multipart statement upload", () => {
  test("uses the shared session renewal behavior without setting a multipart boundary", async () => {
    let request: RequestInit | undefined;
    globalThis.fetch = (async (_url: RequestInfo | URL, init?: RequestInit) => {
      request = init;
      return new Response(JSON.stringify({ imported: 1 }), {
        status: 200,
        headers: { "content-type": "application/json", "x-refreshed-token": "v4.local.renewed" },
      });
    }) as typeof fetch;

    await ingestApi.uploadStatement(new File(["date,amount\n"], "statement.csv"));
    expect(new Headers(request?.headers).get("authorization")).toBe("Bearer v4.local.old-token");
    expect(new Headers(request?.headers).has("content-type")).toBe(false);
    expect(localStorage.getItem("token")).toBe("v4.local.renewed");
  });
});

describe("money moves", () => {
  test("a move sends its once-only key both as the Idempotency-Key header and in the body", async () => {
    let request: RequestInit | undefined;
    globalThis.fetch = (async (_url: RequestInfo | URL, init?: RequestInit) => {
      request = init;
      return new Response(JSON.stringify({ move_id: "m1", status: true }), { status: 200 });
    }) as typeof fetch;

    await movesApi.record({ kind: "allocation", key: "rent", amount_paise: 100, mode: "moved" });
    const header = new Headers(request?.headers).get("idempotency-key");
    const body = JSON.parse(String(request?.body)) as { idempotency_key: string; amount_paise: number };
    expect(header).toBeTruthy();
    expect(body.idempotency_key).toBe(header!);
    expect(body.amount_paise).toBe(100);
  });

  test("a key the caller chose is the one sent", async () => {
    let request: RequestInit | undefined;
    globalThis.fetch = (async (_url: RequestInfo | URL, init?: RequestInit) => {
      request = init;
      return new Response(JSON.stringify({ move_id: "m1", status: true }), { status: 200 });
    }) as typeof fetch;

    await movesApi.record({ kind: "allocation", key: "rent", amount_paise: 100, mode: "moved", idempotency_key: "tap-1" });
    expect(new Headers(request?.headers).get("idempotency-key")).toBe("tap-1");
    expect((JSON.parse(String(request?.body)) as { idempotency_key: string }).idempotency_key).toBe("tap-1");
  });
});
