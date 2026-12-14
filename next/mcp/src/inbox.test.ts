import { expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { buildServer } from "./server.ts";
import { CATEGORIES, SORT_INBOX_PROMPT, maskDigits, shortHash } from "./inbox.ts";

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status });

test("masking hides account, card and phone numbers but keeps amounts and dates", () => {
  const s =
    "Rs 12,500.00 debited from A/c 50100123456789 on 21-11-2026 via card 4111 1111 1111 1234, call 9876543210";
  const m = maskDigits(s);
  expect(m).toContain("Rs 12,500.00");
  expect(m).toContain("21-11-2026");
  expect(m).toContain("A/c XX6789");
  expect(m).toContain("card XX1234");
  expect(m).toContain("call XX3210");
  expect(m).not.toMatch(/\d{8,}/);
});

test("the categories are next's (rules/alerts.rs CATEGORIES)", async () => {
  const src = await Bun.file(new URL("../../src/rules/alerts.rs", import.meta.url).pathname).text();
  const block = /pub const CATEGORIES: &\[&str\] = &\[([\s\S]*?)\];/.exec(src)![1]!;
  const server = [...block.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
  expect(([...CATEGORIES] as string[]).sort()).toEqual(server.sort());
});

async function connect(
  fetchImpl: (path: string, init: RequestInit) => Response,
) {
  const calls: { m: string; p: string; k?: string; b?: any }[] = [];
  const joy = new JoyClient({
    baseUrl: "http://x",
    token: "t",
    fetch: (async (u: string | URL, init: RequestInit) => {
      const p = new URL(String(u)).pathname;
      const h = init.headers as Record<string, string>;
      calls.push({
        m: init.method!,
        p,
        k: h["idempotency-key"],
        b: init.body ? JSON.parse(init.body as string) : undefined,
      });
      return fetchImpl(p, init);
    }) as any,
  });
  const [a, b] = InMemoryTransport.createLinkedPair();
  await buildServer(joy).connect(a);
  const mcp = new Client({ name: "t", version: "0" });
  await mcp.connect(b);
  return { mcp, calls };
}

test("money_unrecognized returns masked texts", async () => {
  const { mcp } = await connect(() =>
    json({
      count: 1,
      items: [
        {
          alert_id: "al1",
          text: "Sent Rs.300 from 123456789012 to CAFE EXAMPLE",
          source: "sms",
          received_at: "2026-11-20 10:00:00",
        },
      ],
    }),
  );
  const r = (await mcp.callTool({
    name: "money_unrecognized",
    arguments: {},
  })) as any;
  expect(r.content[0].text).toContain("XX9012");
  expect(r.content[0].text).not.toContain("123456789012");
});

test("dismiss and parse are keyed, so a retry is done once", async () => {
  const { mcp, calls } = await connect(() => json({ status: true }));
  await mcp.callTool({ name: "money_dismiss_unrecognized", arguments: { alert_id: "al1" } });
  await mcp.callTool({ name: "money_parse_text", arguments: { text: "Sent Rs.300 to CAFE EXAMPLE" } });
  await mcp.callTool({ name: "money_parse_text", arguments: { text: "Sent Rs.300 to CAFE EXAMPLE" } });
  const key = `mcp-parse:${await shortHash("Sent Rs.300 to CAFE EXAMPLE")}`;
  expect(calls).toEqual([
    { m: "POST", p: "/api/ingest/unrecognized/dismiss", k: "mcp-dismiss:al1", b: { alert_id: "al1" } },
    { m: "POST", p: "/api/ingest/parse", k: key, b: { text: "Sent Rs.300 to CAFE EXAMPLE" } },
    { m: "POST", p: "/api/ingest/parse", k: key, b: { text: "Sent Rs.300 to CAFE EXAMPLE" } },
  ]);
});

test("set category and transfer purpose take a fresh key each time (a change back must apply)", async () => {
  const { mcp, calls } = await connect(() => json({ status: true }));
  await mcp.callTool({ name: "money_set_category", arguments: { txn_id: "t1", category: "dates" } });
  await mcp.callTool({ name: "money_set_category", arguments: { txn_id: "t1", category: "dates" } });
  await mcp.callTool({ name: "money_set_transfer_purpose", arguments: { txn_id: "t2", purpose: "card" } });
  expect(calls.map((c) => [c.p, c.b])).toEqual([
    ["/api/ingest/transactions/update", { txn_id: "t1", category: "dates", remember: false }],
    ["/api/ingest/transactions/update", { txn_id: "t1", category: "dates", remember: false }],
    ["/api/moves/purpose", { txn_id: "t2", purpose: "card" }],
  ]);
  expect(calls[0].k).not.toBe(calls[1].k);
});

test("the inbox prompt never asks for a tool that is gone", () => {
  expect(SORT_INBOX_PROMPT).toContain("money_unrecognized");
  expect(SORT_INBOX_PROMPT).toContain("money_parse_text");
  expect(SORT_INBOX_PROMPT).toContain("money_dismiss_unrecognized");
  expect(SORT_INBOX_PROMPT).not.toContain("money_add_transaction");
});

test("parsing an alert clears it only when the parse answers created (T6-I2)", async () => {
  for (const [status, cleared] of [["created", true], ["duplicate", false], ["unrecognized", false]] as const) {
    const { mcp, calls } = await connect((p) => (p === "/api/ingest/parse" ? json({ status, transaction: null }) : json({ status: true })));
    const r = (await mcp.callTool({ name: "money_parse_text", arguments: { text: "Sent Rs.300 to CAFE EXAMPLE", alert_id: "al7" } })) as any;
    expect(r.isError).toBeFalsy();
    expect(calls.map((c) => c.p)).toEqual(cleared ? ["/api/ingest/parse", "/api/ingest/unrecognized/dismiss"] : ["/api/ingest/parse"]);
    if (cleared) expect(calls[1]).toMatchObject({ k: "mcp-dismiss:al7", b: { alert_id: "al7" } });
    expect(r.content[0].text).toContain(cleared ? "cleared from the inbox" : "stays in the inbox");
  }
});

test("the inbox prompt clears a text only on created, never on duplicate", () => {
  expect(SORT_INBOX_PROMPT).toContain("alert_id");
  expect(SORT_INBOX_PROMPT).toContain("only when it answers created");
  expect(SORT_INBOX_PROMPT).not.toContain("created or duplicate");
  // The server's duplicate answer does not name the transaction it matched.
  expect(SORT_INBOX_PROMPT).not.toContain("which existing transaction");
  expect(SORT_INBOX_PROMPT).toContain("the alert was left in place");
});

test("two alerts with the same text are two parses, each cleared after its own payment (fix round 2)", async () => {
  // The server replays a key it has seen (the idempotency layer): a shared key would hand the
  // second alert the first one's `created` and clear it with no payment made.
  // This fake answers `created` for both identical texts, which proves only that the keys differ.
  // The real server would answer `duplicate` the second time (same text, amount and day), and the
  // second alert would then stay in place.
  const seen = new Map<string, string>();
  let created = 0;
  const { mcp, calls } = await connect((p, init) => {
    if (p !== "/api/ingest/parse") return json({ status: true });
    const key = (init.headers as Record<string, string>)["idempotency-key"]!;
    if (!seen.has(key)) seen.set(key, `tx${++created}`);
    return json({ status: "created", transaction: { txn_id: seen.get(key) } });
  });
  const text = "Sent Rs.300 to CAFE EXAMPLE";
  for (const alert_id of ["al1", "al2"]) await mcp.callTool({ name: "money_parse_text", arguments: { text, alert_id } });
  expect(created).toBe(2);
  const parses = calls.filter((c) => c.p === "/api/ingest/parse");
  expect(parses[0].k).not.toBe(parses[1].k);
  expect(calls.map((c) => [c.p, c.b.alert_id ?? null])).toEqual([
    ["/api/ingest/parse", null],
    ["/api/ingest/unrecognized/dismiss", "al1"],
    ["/api/ingest/parse", null],
    ["/api/ingest/unrecognized/dismiss", "al2"],
  ]);
  // The same alert again is the same parse: done once.
  await mcp.callTool({ name: "money_parse_text", arguments: { text, alert_id: "al1" } });
  expect(created).toBe(2);
});
