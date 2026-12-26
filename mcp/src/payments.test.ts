import { describe, expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { buildServer } from "./server.ts";
import { thisMonth } from "./payments.ts";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

type Call = { m: string; p: string; k?: string; b?: any };

/** A stored fixed payment, as the list answers it. */
const STORED = {
  commitment_id: "ac",
  label: "AC EMI",
  amount_paise: 381500,
  day_of_month: 13,
  account_id: "kotak",
  category: "emi",
  bucket: "savings",
  frequency: "monthly",
  due_month: null,
  every_months: 1,
  first_month: null,
  waiting_from: null,
  to_account_id: null,
  active: true,
  start_month: "2026-11",
  end_month: "2027-01",
  spread: false,
  card_id: "main",
  paused_until: null,
};
const CARD = {
  card_id: "main",
  card_name: "Main Card",
  card_bank: "HDFC",
  card_primary_color: [1, 2, 3],
  card_secondary_color: [4, 5, 6],
  last_4_digits: "7420",
  last_total_due_paise: 0,
  last_delta_paise: 0,
  statement_day: null,
  due_day: null,
  credit_limit_paise: 31449600,
  pay_from_account_id: "kotak",
};

async function connect(scopes: string[] | undefined, calls: Call[], added: string[] = ["new"]) {
  const joy = new JoyClient({
    baseUrl: "http://x",
    token: "t",
    fetch: (async (u: string | URL, init: RequestInit) => {
      const h = init.headers as Record<string, string>;
      const p = new URL(String(u)).pathname;
      calls.push({ m: init.method!, p, k: h["idempotency-key"], b: init.body ? JSON.parse(init.body as string) : undefined });
      if (p === "/api/plan/commitment/list") return json([STORED, ...added.map((id) => ({ ...STORED, commitment_id: id }))]);
      if (p === "/api/card/get_card") return json(CARD);
      if (p === "/api/card/breakdown")
        return json({ card_id: "main", name: "Main Card", bill_split: { total_due_paise: 1000000, emi_paise: 381500, card_spending_paise: 618500, already_moved_paise: 0, to_move_paise: 618500, due_date: "2026-12-13" } });
      return json({ id: "new", status: true, card_id: "main" });
    }) as any,
  });
  const server = buildServer(joy, scopes);
  const [a, b] = InMemoryTransport.createLinkedPair();
  await server.connect(a);
  const client = new Client({ name: "t", version: "0" });
  await client.connect(b);
  const tools = (await client.listTools()).tools.map((t) => t.name);
  const call = async (name: string, args: Record<string, unknown>) =>
    (await client.callTool({ name, arguments: args })) as { isError?: boolean; content: { text: string }[] };
  return { tools, call };
}

const posts = (calls: Call[]) => calls.filter((c) => c.m === "POST" && c.p !== "/api/card/get_card");

describe("payments", () => {
  test("this month in India", () => {
    expect(thisMonth(new Date("2026-12-31T19:00:00Z"))).toBe("2027-01");
    expect(thisMonth(new Date("2026-12-16T10:00:00Z"))).toBe("2026-12");
  });
});

describe("payment tools", () => {
  test("they need Change money; reading a bill needs only money:read", async () => {
    const { tools } = await connect(["money:read"], []);
    for (const t of ["money_payment_save", "money_payment_end", "money_card_days"]) expect(tools).not.toContain(t);
    expect(tools).toContain("money_card_bill");
    const both = await connect(["money:read", "money:write"], []);
    for (const t of ["money_payment_save", "money_payment_end", "money_card_days", "money_card_bill"]) expect(both.tools).toContain(t);
  });

  test("save adds a payment paid by a card, its rupees sent as typed, keyed", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    const res = await call("money_payment_save", {
      label: "AC EMI",
      amount_rupees: "3,815",
      bucket: "savings",
      frequency: "monthly",
      day: 13,
      paid_by_card_id: "main",
      end_month: "2027-01",
    });
    expect(res.isError).toBeFalsy();
    expect(posts(calls)).toHaveLength(1);
    const c = posts(calls)[0]!;
    expect(c.p).toBe("/api/plan/commitment/create");
    expect(c.k).toBeTruthy();
    expect(c.b).toEqual({ label: "AC EMI", amount: "3,815", day_of_month: 13, bucket: "savings", frequency: "monthly", card_id: "main", end_month: "2027-01" });
  });

  test("a payment added, deleted and added again is really added: the replayed answer names one that is gone", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls, []);
    await call("money_payment_save", { label: "Gym", amount_rupees: "1,000", bucket: "wants", frequency: "monthly", day: 5 });
    const [first, again] = posts(calls);
    expect(again!.b).toEqual(first!.b);
    expect(again!.k).not.toBe(first!.k);
  });

  test("ending a payment and setting a card's days apply every time they are asked", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    for (let i = 0; i < 2; i++) {
      await call("money_payment_end", { commitment_id: "ac" });
      await call("money_card_days", { card_id: "main", statement_day: 5, due_day: 20 });
    }
    expect(new Set(posts(calls).map((c) => c.k)).size).toBe(4);
  });

  test("save takes a category, and a retry of the same new payment is keyed the same (m6, m7)", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    const args = { label: "Claude", amount_rupees: "2,444", bucket: "wants", frequency: "monthly", day: 5, paid_by_card_id: "main", category: "bills" };
    await call("money_payment_save", args);
    await call("money_payment_save", args);
    await call("money_payment_save", { ...args, amount_rupees: "2,500" });
    const [a, b, c] = posts(calls);
    expect(a!.b).toMatchObject({ category: "bills", card_id: "main" });
    expect(a!.k).toBe(b!.k);
    expect(c!.k).not.toBe(a!.k);
  });

  test("save changes a payment, keeping what it doesn't say; a pause is a change", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    await call("money_payment_save", { commitment_id: "ac", paused_until: "2026-12" });
    const c = posts(calls)[0]!;
    expect(c.p).toBe("/api/plan/commitment/update");
    expect(c.b).toMatchObject({ commitment_id: "ac", label: "AC EMI", amount_paise: 381500, day_of_month: 13, bucket: "savings", card_id: "main", start_month: "2026-11", end_month: "2027-01", paused_until: "2026-12" });
    // Paid from an account instead: the card is cleared.
    await call("money_payment_save", { commitment_id: "ac", paid_by_account_id: "hdfc", amount_rupees: "4000" });
    // The rupees go as typed (the server reads them), in place of the stored paise.
    expect(posts(calls)[1]!.b).toMatchObject({ account_id: "hdfc", card_id: "", amount: "4000" });
    expect(posts(calls)[1]!.b).not.toHaveProperty("amount_paise");
  });

  test("save sets up a budget paid in bits: spread, its last month and a pause (S7-T3)", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    const args = { label: "office travel December", amount_rupees: "360", bucket: "needs", category: "office_travel", frequency: "monthly", day: 1, paid_by_account_id: "hdfc", spread: true, end_month: "2026-12" };
    await call("money_payment_save", args);
    expect(posts(calls)[0]!.b).toMatchObject({ spread: true, end_month: "2026-12", category: "office_travel" });
    await call("money_payment_save", { commitment_id: "ac", paused_until: "2026-12", spread: false });
    expect(posts(calls)[1]!.b).toMatchObject({ spread: false, paused_until: "2026-12" });
  });

  test("a payment paid by both an account and a card is refused before sending", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    const res = await call("money_payment_save", { label: "X", amount_rupees: "1", bucket: "needs", frequency: "monthly", day: 1, paid_by_account_id: "a", paid_by_card_id: "c" });
    expect(res.isError).toBe(true);
    expect(posts(calls)).toHaveLength(0);
  });

  test("end sets its last month to this month and deletes nothing", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    await call("money_payment_end", { commitment_id: "ac" });
    expect(posts(calls).map((c) => c.p)).toEqual(["/api/plan/commitment/update"]);
    expect(posts(calls)[0]!.b).toMatchObject({ commitment_id: "ac", end_month: thisMonth(new Date()), card_id: "main" });
  });

  test("save switches a payment back on, keeping the rest", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    await call("money_payment_save", { commitment_id: "ac", active: false });
    await call("money_payment_save", { commitment_id: "ac", active: true });
    expect(posts(calls)[0]!.b).toMatchObject({ commitment_id: "ac", label: "AC EMI", amount_paise: 381500, active: false });
    expect(posts(calls)[1]!.b).toMatchObject({ active: true, end_month: "2027-01" });
  });

  test("delete removes one payment by id, keyed; an unknown id sends nothing", async () => {
    const calls: Call[] = [];
    const { call, tools } = await connect(["money:read", "money:write"], calls);
    expect(tools).toContain("money_payment_delete");
    const res = await call("money_payment_delete", { commitment_id: "ac" });
    expect(res.content[0]!.text).toBe("Deleted AC EMI.");
    expect(posts(calls)).toEqual([{ m: "POST", p: "/api/plan/commitment/delete", k: "mcp-payment-delete:ac", b: { id: "ac" } }]);
    const missing = await call("money_payment_delete", { commitment_id: "nope" });
    expect(missing.isError).toBe(true);
    expect(posts(calls)).toHaveLength(1);
  });

  test("card days set the statement and due day, keeping the rest of the card", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    await call("money_card_days", { card_id: "main", statement_day: 23, due_day: 13 });
    const c = posts(calls)[0]!;
    expect(c.p).toBe("/api/card/update");
    expect(c.b).toEqual({
      card_id: "main",
      card_name: "Main Card",
      card_bank: "HDFC",
      card_primary_color: [1, 2, 3],
      card_secondary_color: [4, 5, 6],
      last_4_digits: "7420",
      statement_day: 23,
      due_day: 13,
      credit_limit_paise: 31449600,
      pay_from_account_id: "kotak",
    });
  });

  test("card bill reads the split", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read"], calls);
    const res = await call("money_card_bill", { card_id: "main" });
    expect(calls.map((c) => [c.m, c.p])).toEqual([["POST", "/api/card/breakdown"]]);
    expect(JSON.parse(res.content[0]!.text)).toMatchObject({ card: "Main Card", bill_split: { emi_paise: 381500, to_move_paise: 618500 } });
  });
});
