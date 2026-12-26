import { describe, expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { buildServer } from "./server.ts";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

async function connect(scopes?: string[], fetch: any = async () => json({})) {
  const server = buildServer(new JoyClient({ baseUrl: "http://x", token: "t", fetch }), scopes);
  const [a, b] = InMemoryTransport.createLinkedPair();
  await server.connect(a);
  const client = new Client({ name: "t", version: "0" });
  await client.connect(b);
  const tools = (await client.listTools()).tools.map((t) => t.name).sort();
  // With no prompt at all the server doesn't offer prompts/list.
  const prompts = await client.listPrompts().then((r) => r.prompts.map((p) => p.name).sort(), () => [] as string[]);
  return { client, tools, prompts };
}

const MONEY_READS = [
  "money_accounts",
  "money_bills_upcoming",
  "money_calendar_targets",
  "money_can_i_spend",
  "money_card_bill",
  "money_cards",
  "money_dates_funding",
  "money_goals",
  "money_groceries",
  "money_month_review",
  "money_planning",
  "money_questions",
  "money_rollover",
  "money_summary",
  "money_surplus",
  "money_transactions",
  "money_transfers_in",
  "money_uncategorized_payees",
  "money_unrecognized",
  "money_wants",
];
const DATES_READS = [
  "dates_coming_up",
  "dates_custom",
  "dates_groups",
  "dates_jar",
  "dates_kept",
  "dates_month",
  "dates_near",
  "dates_packs",
  "dates_regulars",
  "dates_settle",
  "dates_slips",
  "dates_summary",
  "dates_year",
  "pending_did_it_happen",
  "preview_draw",
];
const DATES_WRITES = ["dates_create_custom", "dates_dress_custom", "dates_edit_custom", "dates_link_transactions", "dates_merge_slip"];
const MONEY_WRITES = [
  "money_add_transaction",
  "money_card_days",
  "money_categorize_payee",
  "money_fix_transaction",
  "money_goal_put_away",
  "money_goal_save",
  "money_goal_skip",
  "money_parse_text",
  "money_payee_rule",
  "money_payment_delete",
  "money_payment_end",
  "money_payment_save",
  "money_set_balance",
  "money_set_category",
  "money_set_transfer_purpose",
];
const BOTH_READS = ["get_brief", "query", "query_schema"];
const sorted = (...lists: string[][]) => lists.flat().sort();

describe("a token sees exactly the tools its scopes allow", () => {
  test("money:read: the money reads only", async () => {
    const { tools, prompts } = await connect(["money:read"]);
    expect(tools).toEqual(sorted(MONEY_READS));
    expect(prompts).toEqual([]);
  });

  test("dates:read: the dates reads only", async () => {
    const { tools, prompts } = await connect(["dates:read"]);
    expect(tools).toEqual(sorted(DATES_READS));
    expect(prompts).toEqual(["plan_outing"]);
  });

  test("dates:read + dates:write adds the three dates writes", async () => {
    const { tools, prompts } = await connect(["dates:read", "dates:write"]);
    expect(tools).toEqual(sorted(DATES_READS, DATES_WRITES));
    expect(prompts).toEqual(["dress_custom_dates", "plan_outing"]);
  });

  test("both reads add query; the writes come with their scopes", async () => {
    expect((await connect(["money:read", "dates:read"])).tools).toEqual(sorted(MONEY_READS, DATES_READS, BOTH_READS));
    expect((await connect(["money:read", "money:write"])).tools).toEqual(sorted(MONEY_READS, MONEY_WRITES));
    expect((await connect(["money:read", "inbox:write"])).tools).toEqual(sorted(MONEY_READS, ["money_dismiss_unrecognized"]));
  });

  test("an old token's leftover scope (analysis:write) adds nothing", async () => {
    expect((await connect(["money:read", "analysis:write"])).tools).toEqual(sorted(MONEY_READS));
  });

  test("a prompt appears only when every tool it drives does", async () => {
    expect((await connect(["money:write", "inbox:write"])).prompts).not.toContain("sort_inbox");
    expect((await connect(["money:read", "money:write", "inbox:write"])).prompts).toContain("sort_inbox");
  });

  test("locally (no scopes) everything is offered, and nothing dropped comes back", async () => {
    const { tools, prompts } = await connect();
    expect(tools).toEqual(sorted(MONEY_READS, DATES_READS, BOTH_READS, MONEY_WRITES, DATES_WRITES, ["money_dismiss_unrecognized"]));
    expect(prompts).toEqual(["dress_custom_dates", "plan_outing", "sort_inbox"]);
    // Dropped for the cutover (D10): no next endpoint, a feature that is gone, or web-only for now (D21).
    for (const gone of [
      "pace_status",
      "money_insights",
      "money_analytics",
      "money_forecast",
      "money_year_outflows",
      "money_checkin",
      "money_reconcile",
      "money_delete_transaction",
      "rewards_fund",
      "rewards_list",
      "save_analysis",
    ])
      expect(tools).not.toContain(gone);
    expect(prompts).not.toContain("analyse_money");
  });
});

test("a refused call shows joy's own message", async () => {
  const { client } = await connect(undefined, async () =>
    json({ code: "forbidden", field: null, message: "Start Dates or join your partner first." }, 403),
  );
  const res = (await client.callTool({ name: "dates_jar", arguments: {} })) as {
    isError?: boolean;
    content: { text: string }[];
  };
  expect(res.isError).toBe(true);
  expect(res.content[0].text).toBe("Start Dates or join your partner first.");
});

test("reads go to next's own routes", async () => {
  const calls: string[] = [];
  const { client } = await connect(["money:read", "dates:read"], async (u: URL) => {
    const url = new URL(String(u));
    calls.push(url.pathname + url.search);
    return json({});
  });
  for (const name of ["money_accounts", "money_cards", "money_wants", "money_questions", "dates_groups"])
    await client.callTool({ name, arguments: {} });
  await client.callTool({ name: "money_transactions", arguments: { month: "2026-11" } });
  await client.callTool({ name: "money_transfers_in", arguments: { days: 30 } });
  expect(calls).toEqual([
    "/api/accounts",
    "/api/card/get_all_cards",
    "/api/wants",
    "/api/money/questions",
    "/api/dates/groups",
    "/api/ingest/transactions?month=2026-11",
    "/api/moves/transfers?days=30",
  ]);
});

test("set balance sends the rupees as typed; the server turns them into paise", async () => {
  const calls: string[] = [];
  const { client } = await connect(["money:read", "money:write"], async (u: URL, init: RequestInit) => {
    calls.push(`${new URL(String(u)).pathname} ${init.body}`);
    return json({ status: true, account_name: "Cash", balance_paise: 455500 });
  });
  const res = (await client.callTool({ name: "money_set_balance", arguments: { account_id: "cash", balance_rupees: "4,555" } })) as {
    content: { text: string }[];
  };
  expect(calls).toEqual([`/api/account/update_balance {"account_id":"cash","balance":"4,555"}`]);
  expect(res.content[0].text).toBe("Set Cash to ₹4,555.");
});

test("can I spend asks next's afford route with its question, changing nothing", async () => {
  const calls: { p: string; b: unknown }[] = [];
  const { client } = await connect(["money:read"], async (u: URL, init: RequestInit) => {
    calls.push({ p: new URL(String(u)).pathname, b: JSON.parse(String(init.body)) });
    return json({ verdict: "yes" });
  });
  await client.callTool({ name: "money_can_i_spend", arguments: { amount_paise: 500000 } });
  await client.callTool({ name: "money_can_i_spend", arguments: { amount_paise: 500000, emi_months: 6, when: "2027-03" } });
  expect(calls).toEqual([
    { p: "/api/plan/afford", b: { amount_paise: 500000, pay: { mode: "now" } } },
    { p: "/api/plan/afford", b: { amount_paise: 500000, pay: { mode: "emi", months: 6, rate_bps: 0, fee_paise: 0 }, when: "2027-03" } },
  ]);
});

test("the page's ready picker buttons are left out of the money reads; the figures stay", async () => {
  const pot = { pot: "myself", label: "Just spending", finish: "chips", options: [], write: null, in_split: true };
  const { client } = await connect(["money:read"], async (u: URL) => {
    const path = new URL(String(u)).pathname;
    if (path === "/api/ingest/transactions") return json([{ txn_id: "t1", amount_paise: 100, guess: "myself", picker: [pot] }]);
    const goal = { pot: "goal", label: "A goal", finish: "list", in_split: true, write: null, options: [{ value: "want:a", label: "Want A", write: { route: "answer", body: {} } }] };
    return json([{ txn_id: "q1", due_paise: 50, guess: "savings", picker: [pot, goal], start: [], said: [{ words: "Invested", amount_paise: 50 }] }]);
  });
  const read = async (name: string) => JSON.parse(((await client.callTool({ name, arguments: {} })) as any).content[0].text);
  expect(await read("money_transactions")).toEqual([{ txn_id: "t1", amount_paise: 100 }]);
  // A question's choices are its picker in words: each pot and what it names, without the writes.
  expect(await read("money_questions")).toEqual([
    { txn_id: "q1", due_paise: 50, said: [{ words: "Invested", amount_paise: 50 }], choices: [{ pot: "Just spending" }, { pot: "A goal", names: ["Want A"] }] },
  ]);
});
