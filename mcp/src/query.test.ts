import { describe, expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { NOTES, load, refuse, run, runLimited } from "./query.ts";
import { buildServer } from "./server.ts";

const EXPORT = {
  exported_on: "2026-12-07",
  data: {
    transactions: [
      { txn_id: "t1", account_id: "a1", occurred_on: "2026-11-02", direction: "debit", amount_paise: 45000, merchant: "CAFE EXAMPLE", raw_text: "Sent Rs.450 from A/c 123456789012 to cafe.example@okbank" },
      { txn_id: "t2", account_id: "a1", occurred_on: "2026-11-20", direction: "debit", amount_paise: 30050, merchant: "CAFE EXAMPLE", raw_text: null, note: "DATE FOOD" },
      { txn_id: "t3", account_id: null, occurred_on: "2026-12-01", direction: "credit", amount_paise: 10000000, merchant: "EMPLOYER EXAMPLE", category_locked: 1 },
    ],
    goals: [],
    dates: {
      dates: [{ id: 1, activity_id: 7, outcome: "did_it", actual_cost: 120000 }],
      slips: [{ id: 7, title: "Example walk" }],
      wants: [],
    },
  },
};

describe("the export as a database", () => {
  const l = load(EXPORT);

  test("tables, Dates prefixed, empty ones listed but not created", () => {
    expect(l.tables.map((t) => t.name)).toEqual(["transactions", "goals", "dates_history", "dates_slips", "dates_wants"]);
    expect(l.tables[0].columns).toContain("category_locked");
    expect(() => run(l, "SELECT * FROM goals")).toThrow(/no such table/);
  });

  test("sums are exact paise, joins across Money and Dates work", () => {
    const r = run(l, "SELECT merchant, SUM(amount_paise) FROM transactions WHERE direction = 'debit' GROUP BY merchant");
    expect(r.rows).toEqual([["CAFE EXAMPLE", 75050]]);
    const d = run(l, "SELECT s.title, h.actual_cost FROM dates_history h JOIN dates_slips s ON s.id = h.activity_id");
    expect(d.rows).toEqual([["Example walk", 120000]]);
  });

  test("long digit runs are masked in text, never in keys", () => {
    const r = run(l, "SELECT raw_text, txn_id FROM transactions WHERE txn_id = 't1'");
    expect(r.rows[0][0]).toBe("Sent Rs.450 from A/c XX9012 to cafe.example@okbank");
    expect(r.rows[0][1]).toBe("t1");
  });

  test("a row missing a column reads as NULL", () => {
    expect(run(l, "SELECT category_locked FROM transactions WHERE txn_id = 't1'").rows).toEqual([[null]]);
  });

  test("the limit truncates and says so", () => {
    const r = run(l, "SELECT txn_id FROM transactions ORDER BY occurred_on", 2);
    expect(r.rows).toEqual([["t1"], ["t2"]]);
    expect(r.truncated).toBe(true);
    expect(run(l, "SELECT txn_id FROM transactions", 3).truncated).toBe(false);
  });

  test("the database cannot be written", () => {
    expect(() => l.db.run("DELETE FROM transactions")).toThrow();
  });
});

describe("only one plain SELECT runs", () => {
  test.each([
    ["SELECT 1", null],
    ["  with x as (select 1) select * from x;  ", null],
    ["SELECT ';' AS semi", null],
    ["SELECT 'attach' AS word", null],
    ["DELETE FROM transactions", "Only a SELECT"],
    ["SELECT 1; DROP TABLE transactions", "One statement"],
    ["ATTACH DATABASE '/tmp/x' AS x", "Only a SELECT"],
    ["SELECT 1 /* ; */ ; PRAGMA query_only = OFF", "One statement"],
    ["WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n", "RECURSIVE"],
    ["SELECT * FROM pragma_table_info('transactions')", null],
  ])("%s", (sql, why) => {
    const got = refuse(sql);
    if (why === null) expect(got).toBeNull();
    else expect(got).toContain(why);
  });
});

test("through the server: one export fetch serves several queries", async () => {
  let fetches = 0;
  const fetch = async () => (fetches++, new Response(JSON.stringify(EXPORT)));
  const server = buildServer(new JoyClient({ baseUrl: "http://q", token: "query-test", fetch: fetch as any }), ["money:read", "dates:read"]);
  const [a, b] = InMemoryTransport.createLinkedPair();
  await server.connect(a);
  const client = new Client({ name: "t", version: "0" });
  await client.connect(b);

  const call = async (name: string, args: Record<string, unknown>) =>
    (await client.callTool({ name, arguments: args })) as { isError?: boolean; content: { text: string }[] };

  const schema = JSON.parse((await call("query_schema", {})).content[0].text);
  expect(schema.tables.find((t: any) => t.name === "goals").columns).toBe("(empty)");
  const r = JSON.parse((await call("query", { sql: "SELECT COUNT(*) AS n FROM transactions" })).content[0].text);
  expect(r).toMatchObject({ columns: ["n"], rows: [[3]], data_as_of: "2026-12-07" });
  expect(fetches).toBe(1);

  const bad = await call("query", { sql: "UPDATE transactions SET amount_paise = 0" });
  expect(bad.isError).toBe(true);
  expect(bad.content[0].text).toContain("Only a SELECT");
  const typo = await call("query", { sql: "SELECT nope FROM transactions" });
  expect(typo.isError).toBe(true);
  expect(typo.content[0].text).toContain("no such column");

  await call("query", { sql: "SELECT 1", fresh: true });
  expect(fetches).toBe(2);
});

test("the notes describe next's tables and name only tools that exist", () => {
  const all = NOTES.join("\n");
  for (const n of ["note", "date_group_skips", "dates_date_payments", "card_snapshots", "money_summary"]) expect(all).toContain(n);
  for (const gone of ["money_forecast", "money_reconcile", "rewards_fund", "analyses"]) expect(all).not.toContain(gone);
});

const HANG = "WITH x(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM x) SELECT count(*) FROM x";

describe("a query that never ends", () => {
  test("queries run one at a time; one waiting behind a runaway is refused, the process is going away", async () => {
    const l = load({ exported_on: "2026-01-01", data: { transactions: [{ txn_id: "t1" }] } });
    let fired = 0;
    const slow = runLimited(l, HANG, 200, 500, () => fired++);
    const waiting = runLimited(l, "SELECT txn_id FROM transactions", 200, 500, () => fired++);
    await expect(slow).rejects.toThrow(/too long/);
    await expect(waiting).rejects.toThrow(/restarting/);
    expect(fired).toBe(1);
  });
  test("two ordinary queries at once both answer, in order", async () => {
    const l = load({ exported_on: "2026-01-01", data: { transactions: [{ txn_id: "a" }, { txn_id: "b" }] } });
    const [x, y] = await Promise.all([runLimited(l, "SELECT txn_id FROM transactions ORDER BY txn_id"), runLimited(l, "SELECT count(*) FROM transactions")]);
    expect(x.rows).toEqual([["a"], ["b"]]);
    expect(y.rows).toEqual([[2]]);
  });
  test("is stopped with a clear message instead of hanging the connector", async () => {
    const l = load({ exported_on: "2026-01-01", data: { transactions: [{ txn_id: "t1", amount_paise: 100 }] } });
    const started = Date.now();
    let fired = 0;
    await expect(runLimited(l, HANG, 200, 2000, () => fired++)).rejects.toThrow(/too long/);
    expect(Date.now() - started).toBeLessThan(3000);
    expect(fired).toBe(1);
    // The next query still works.
    expect((await runLimited(l, "SELECT txn_id FROM transactions")).rows).toEqual([["t1"]]);
  });
  test("an ordinary query gives the same answer as run", async () => {
    const l = load({ exported_on: "2026-01-01", data: { transactions: [{ txn_id: "a" }, { txn_id: "b" }, { txn_id: "c" }] } });
    const r = await runLimited(l, "SELECT txn_id FROM transactions ORDER BY txn_id", 2);
    expect(r.rows).toEqual([["a"], ["b"]]);
    expect(r.truncated).toBe(true);
    await expect(runLimited(l, "DELETE FROM transactions")).rejects.toThrow();
  });
});
