import { expect, test } from "bun:test";
import { JoyClient, WRITE_PATHS, configFromEnv, writable } from "./client.ts";
import { tools } from "./tools.ts";

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status });

test("only GET, only /api/", async () => {
  const seen: string[] = [];
  const c = new JoyClient({
    baseUrl: "http://x",
    token: "t",
    fetch: (async (u: URL, init: RequestInit) => {
      seen.push(`${init.method} ${u.pathname} ${(init.headers as Record<string, string>).authorization}`);
      return json({ ok: 1 });
    }) as any,
  });
  await c.get("/api/dashboard/summary");
  expect(seen).toEqual(["GET /api/dashboard/summary Bearer t"]);
  expect(c.get("/healthz")).rejects.toThrow();
});

test("a 404 stays a plain not-found", () => {
  const c = new JoyClient({
    baseUrl: "http://x",
    token: "t",
    fetch: (async () => json({ message: "Slip not found" }, 404)) as any,
  });
  expect(c.get("/api/dates/slips")).rejects.toThrow("Not found.");
});

test("config needs the caller's scoped token: no password sign-in", () => {
  expect(() => configFromEnv({})).toThrow();
  expect(() => configFromEnv({ JOY_USERNAME: "u", JOY_PASSWORD: "p" })).toThrow();
  expect(configFromEnv({ JOY_TOKEN: "t" }).baseUrl).toBe("https://joy.fly.dev");
  expect(configFromEnv({ JOY_TOKEN: "t", JOY_URL: "http://localhost:3300/" }).baseUrl).toBe("http://localhost:3300");
});

test("tool names are unique and paths stay under /api/", () => {
  expect(new Set(tools.map((t) => t.name)).size).toBe(tools.length);
  for (const t of tools)
    expect(t.path({ year: 2026, month: 1 }).startsWith("/api/")).toBe(true);
});

test("a write posts once with an idempotency key", async () => {
  const calls: { m: string; p: string; k: string; b: any }[] = [];
  const c = new JoyClient({
    baseUrl: "http://x",
    token: "t",
    fetch: (async (u: string, init: RequestInit) => {
      const h = init.headers as Record<string, string>;
      calls.push({ m: init.method!, p: new URL(u).pathname, k: h["idempotency-key"], b: JSON.parse(init.body as string) });
      return json({ status: true });
    }) as any,
  });
  expect(await c.post("/api/ingest/parse", { text: "T" }, "key-1")).toEqual({ status: true });
  expect(calls).toEqual([{ m: "POST", p: "/api/ingest/parse", k: "key-1", b: { text: "T" } }]);
  expect(c.post("/api/ingest/parse", { text: "T" }, "")).rejects.toThrow("idempotency key");
});

test("the writable paths are exactly the cutover's write tools, the afford question (F-I12), the payments tools (S6-R1), the goal tools and the restored transaction tools", () => {
  expect([...WRITE_PATHS].sort()).toEqual(
    [
      "/api/account/update_balance",
      "/api/dates/groups/confirm",
      "/api/ingest/parse",
      "/api/ingest/transactions/update",
      "/api/ingest/transactions/create",
      "/api/ingest/payees/categorize",
      "/api/ingest/rules/set",
      "/api/ingest/unrecognized/dismiss",
      "/api/moves/purpose",
      "/api/plan/afford",
      "/api/plan/commitment/create",
      "/api/plan/commitment/update",
      "/api/plan/commitment/delete",
      "/api/goals/update",
      "/api/goals/archive",
      "/api/goals/skip",
      "/api/card/update",
      "/api/card/get_card",
      "/api/card/breakdown",
    ].sort(),
  );
  // Dropped tools' paths (D10), deleting a transaction (web-only), and anything else.
  for (const p of [
    "/api/analyses",
    "/api/ingest/transactions/delete",
    "/api/ingest/transactions/unlock",
    "/api/dates/groups/skip",
    "/api/tokens",
    "/api/couple/leave",
    // A card is never created or deleted by the connector; a goal is never created, brought back,
    // bought or paid into by it (21 Dec: only the changes the owner asked for).
    "/api/goals/create",
    "/api/goals/unarchive",
    "/api/goals/bought",
    "/api/goals/contribute",
    "/api/card/create",
    "/api/card/delete",
  ])
    expect([p, writable(p)]).toEqual([p, false]);
});

test("every path a tool posts to is writable, and every writable path has a tool", async () => {
  // A tool whose path is missing from WRITE_PATHS fails at run time with "cannot be written".
  const dir = new URL(".", import.meta.url).pathname;
  const paths = new Set<string>();
  for (const f of ["server.ts", "custom.ts", "dates.ts", "payments.ts", "goals.ts", "restored.ts"]) {
    const src = await Bun.file(dir + f).text();
    for (const m of src.matchAll(/client\.post\(\s*["`]([^"`]+)["`]/g)) paths.add(m[1]!);
  }
  for (const p of paths)
    expect([p, writable(p.replace(/\$\{[^}]+\}/g, "42"))]).toEqual([p, true]);
  for (const p of WRITE_PATHS) expect([p, paths.has(p)]).toEqual([p, true]);
});
