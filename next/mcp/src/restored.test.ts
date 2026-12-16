import { expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { buildServer } from "./server.ts";
import { upcomingKept } from "./restored.ts";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
type Call = { p: string; b: unknown; k: string | undefined };

async function connect(scopes: string[] | undefined, answer: (path: string) => unknown) {
  const calls: Call[] = [];
  const fetch = async (u: URL, init: RequestInit) => {
    const url = new URL(String(u));
    const h = init.headers as Record<string, string>;
    calls.push({ p: url.pathname + url.search, b: init.body ? JSON.parse(String(init.body)) : undefined, k: h["idempotency-key"] });
    return json(answer(url.pathname));
  };
  const server = buildServer(new JoyClient({ baseUrl: "http://x", token: "t", fetch: fetch as any }), scopes);
  const [a, b] = InMemoryTransport.createLinkedPair();
  await server.connect(a);
  const client = new Client({ name: "t", version: "0" });
  await client.connect(b);
  const call = async (name: string, args: Record<string, unknown> = {}) =>
    ((await client.callTool({ name, arguments: args })) as { isError?: boolean; content: { text: string }[] });
  return { calls, call };
}

test("add a transaction sends the rupees as typed, keyed by its words so a retry adds once", async () => {
  const { calls, call } = await connect(["money:read", "money:write"], () => ({ txn_id: "t9" }));
  const args = { occurred_on: "2026-12-15", direction: "debit", amount_rupees: "1,250.50", merchant: "Tea", category: "food", account_id: "cash" };
  const res = await call("money_add_transaction", args);
  await call("money_add_transaction", args);
  await call("money_add_transaction", { ...args, occurrence: 2 });
  expect(calls[0]!.p).toBe("/api/ingest/transactions/create");
  expect(calls[0]!.b).toEqual({ occurred_on: "2026-12-15", direction: "debit", amount: "1,250.50", merchant: "Tea", category: "food", account_id: "cash" });
  expect(calls[0]!.k).toBe(calls[1]!.k);
  expect(calls[2]!.k).not.toBe(calls[0]!.k);
  expect(res.content[0]!.text).toContain("t9");
});

test("add from an unread text clears that alert once it is saved, when the token may", async () => {
  const { calls, call } = await connect(["money:read", "money:write", "inbox:write"], () => ({ txn_id: "t1", status: true }));
  await call("money_add_transaction", { occurred_on: "2026-12-15", direction: "debit", amount_rupees: "99", category: "food", alert_id: "a1" });
  expect(calls.map((c) => c.p)).toEqual(["/api/ingest/transactions/create", "/api/ingest/unrecognized/dismiss"]);
  expect((calls[0]!.b as { category: string }).category).toBe("food");
  expect(calls[1]!.b).toEqual({ alert_id: "a1" });
});

test("fix a transaction sends only what changes; the amount as paise from the rupees", async () => {
  const { calls, call } = await connect(["money:read", "money:write"], () => ({ status: true, recategorized: 0 }));
  await call("money_fix_transaction", { txn_id: "t1", amount_rupees: "350", occurred_on: "2026-12-14", payee: "Chai" });
  await call("money_fix_transaction", { txn_id: "t1", category: "food" });
  const nothing = await call("money_fix_transaction", { txn_id: "t1" });
  expect(calls.map((c) => c.b)).toEqual([
    { txn_id: "t1", amount_paise: 35000, occurred_on: "2026-12-14", merchant: "Chai" },
    { txn_id: "t1", category: "food" },
  ]);
  expect(calls[0]!.k).not.toBe(calls[1]!.k);
  expect(nothing.content[0]!.text).toContain("Nothing to change");
});

test("payees: listed through next's route, and one tagged across its rows", async () => {
  const { calls, call } = await connect(["money:read", "money:write"], (p) => (p.endsWith("/categorize") ? { updated: 3 } : { payees: [] }));
  await call("money_uncategorized_payees", { days: 90, limit: 10 });
  const res = await call("money_categorize_payee", { payee: "RAVI KUMAR", category: "people", remember: true, days: 90 });
  expect(calls[0]!.p).toBe("/api/ingest/payees?status=uncategorized&days=90&limit=10");
  expect(calls[1]!).toMatchObject({ p: "/api/ingest/payees/categorize", b: { payee: "RAVI KUMAR", category: "people", remember: true, days: 90 } });
  expect(calls[1]!.k).toBeTruthy();
  expect(res.content[0]!.text).toBe("Tagged 3 row(s) of RAVI KUMAR as people. Remembered for future imports.");
});

test("the brief is Today, the month review is next's review route", async () => {
  const { calls, call } = await connect(["money:read", "dates:read"], () => ({}));
  await call("get_brief");
  await call("money_month_review", { start: "2026-11-01" });
  await call("money_month_review");
  expect(calls.map((c) => c.p)).toEqual(["/api/today", "/api/review/month?start=2026-11-01", "/api/review/month"]);
});

test("dates coming up: kept dates from today to `days` ahead, soonest first; a sealed one stays sealed", () => {
  const kept = {
    months: [
      {
        label: "January",
        items: [{ id: 3, sealed: false, title: "Far", place: "", day: "2027-01-20", planned_label: "", hints: [] }],
      },
      {
        label: "December",
        items: [
          { id: 2, sealed: true, title: "", place: "", day: "2026-12-20", planned_label: "Sun 20 Dec, 7:00 pm", hints: ["Dress warm"] },
          { id: 1, sealed: false, title: "Sea face walk", place: "Marine Drive", day: "2026-12-17", planned_label: "", hints: [] },
          { id: 0, sealed: false, title: "Past", place: "", day: "2026-12-10", planned_label: "", hints: [] },
        ],
      },
    ],
  };
  expect(upcomingKept(kept, "2026-12-16", 14)).toEqual([
    { history_id: 1, day: "2026-12-17", when: "", title: "Sea face walk", place: "Marine Drive", sealed: false, hints: [] },
    { history_id: 2, day: "2026-12-20", when: "Sun 20 Dec, 7:00 pm", title: "", place: "", sealed: true, hints: ["Dress warm"] },
  ]);
});

test("dates_coming_up reads the kept list", async () => {
  const { calls, call } = await connect(["dates:read"], () => ({ months: [] }));
  const res = await call("dates_coming_up", { days: 7 });
  expect(calls.map((c) => c.p)).toEqual(["/api/dates/kept"]);
  expect(JSON.parse(res.content[0]!.text)).toEqual({ days: 7, dates: [] });
});

test("a payee is never tagged office travel or transfer, and a hand entry always says its category", async () => {
  const { calls, call } = await connect(["money:read", "money:write"], () => ({ updated: 1, txn_id: "t" }));
  for (const category of ["office_travel", "transfer", "uncategorized"]) {
    const res = await call("money_categorize_payee", { payee: "METRO", category });
    expect(res.isError).toBe(true);
  }
  const res = await call("money_add_transaction", { occurred_on: "2026-12-15", direction: "debit", amount_rupees: "99" });
  expect(res.isError).toBe(true);
  expect(calls).toEqual([]);
});
