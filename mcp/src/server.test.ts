import { describe, expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { buildServer, pace } from "./server.ts";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

async function connect(scopes?: string[], fetch: any = async () => json({})) {
  const server = buildServer(new JoyClient({ baseUrl: "http://x", token: "t", fetch }), scopes);
  const [a, b] = InMemoryTransport.createLinkedPair();
  await server.connect(a);
  const client = new Client({ name: "t", version: "0" });
  await client.connect(b);
  const tools = (await client.listTools()).tools.map((t) => t.name);
  // With no prompt at all the server doesn't offer prompts/list.
  const prompts = await client.listPrompts().then((r) => r.prompts.map((p) => p.name), () => [] as string[]);
  return { client, tools, prompts };
}

describe("a token only sees what its scopes allow", () => {
  test("money-only: no Dates tool, nothing combined, nothing that writes", async () => {
    const { tools, prompts } = await connect(["money:read"]);
    expect(tools).toContain("money_summary");
    expect(tools).toContain("money_unrecognized");
    for (const t of tools) {
      expect(t.startsWith("dates_")).toBe(false);
      expect(["get_brief", "pace_status", "query", "query_schema", "preview_draw", "save_analysis", "money_add_transaction"]).not.toContain(t);
    }
    expect(prompts).toEqual([]);
  });

  test("dates-only: the jar, never money", async () => {
    const { tools, prompts } = await connect(["dates:read"]);
    expect(tools).toContain("dates_near");
    expect(tools).toContain("preview_draw");
    expect(tools).toContain("pending_did_it_happen");
    expect(tools.some((t) => t.startsWith("money_") || t.startsWith("rewards_"))).toBe(false);
    expect(prompts).toEqual(["plan_outing"]);
  });

  test("a prompt appears only when every tool it drives does", async () => {
    expect((await connect(["money:read", "analysis:write"])).prompts).not.toContain("analyse_money");
    expect((await connect(["money:read", "dates:read", "analysis:write"])).prompts).toContain("analyse_money");
    expect((await connect(["money:write", "inbox:write"])).prompts).not.toContain("sort_inbox");
    expect((await connect(["money:read", "money:write", "inbox:write"])).prompts).toContain("sort_inbox");
  });

  test("locally (no scopes) everything is offered", async () => {
    const { tools, prompts } = await connect();
    expect(tools).toContain("save_analysis");
    expect(tools).toContain("dates_dress_custom");
    expect(prompts.sort()).toEqual(["analyse_money", "dress_custom_dates", "plan_outing", "sort_inbox"]);
  });
});

test("adding from an alert without inbox:write never tries to clear it", async () => {
  const paths: string[] = [];
  const { client } = await connect(["money:read", "money:write"], async (u: URL, init: RequestInit) => {
    paths.push(`${init.method} ${new URL(String(u)).pathname}`);
    return json({ txn_id: "t1" });
  });
  const res = (await client.callTool({
    name: "money_add_transaction",
    arguments: { occurred_on: "2026-11-20", direction: "debit", amount_rupees: "450", alert_id: "al1" },
  })) as { content: { text: string }[] };
  expect(paths).toEqual(["POST /api/ingest/transactions/create"]);
  expect(res.content[0].text).toContain("can't clear the inbox");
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

test("pace is a straight line through the month", () => {
  expect(pace("2026-11-15", 4000, 6000)).toEqual({ status: "ahead", spent_paise: 4000, expected_by_today_paise: 3000 });
  expect(pace("2026-11-15", 3000, 6000).status).toBe("on_pace");
  expect(pace("2026-11-30", 1, 6000).status).toBe("behind");
  expect(pace("2026-11-30", 1, null).status).toBe("no_budget");
});

test("delete and set balance go to joy's own routes, in paise", async () => {
  const calls: string[] = [];
  const { client } = await connect(["money:read", "money:write"], async (u: URL, init: RequestInit) => {
    calls.push(`${new URL(String(u)).pathname} ${init.body}`);
    return json({ status: true });
  });
  await client.callTool({ name: "money_delete_transaction", arguments: { txn_id: "t9" } });
  await client.callTool({ name: "money_set_balance", arguments: { account_id: "cash", balance_rupees: "4,555" } });
  await client.callTool({ name: "money_set_balance", arguments: { account_id: "cash", balance_rupees: "0" } });
  expect(calls).toEqual([
    `/api/ingest/transactions/delete {"txn_id":"t9"}`,
    `/api/account/update_balance {"account_id":"cash","balance_paise":455500}`,
    `/api/account/update_balance {"account_id":"cash","balance_paise":0}`,
  ]);
  const { tools } = await connect(["money:read"]);
  expect(tools).not.toContain("money_delete_transaction");
});
