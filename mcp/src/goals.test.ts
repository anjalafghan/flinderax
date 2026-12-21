import { describe, expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { buildServer } from "./server.ts";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
type Call = { m: string; p: string; k?: string; b?: any };

const BACKUP = {
  id: "bk", name: "savings backup", kind: "custom", bucket: "needs", target_paise: 10_000_000, target_date: "2027-07-30",
  priority: 3, repeat_months: null, hold: "move", safety_net: true, account_id: null, saved_paise: 2_410_707,
};
const PHONE = { ...BACKUP, id: "ph", name: "new iPhone", safety_net: false, target_date: "2028-06-23", priority: 5 };

async function connect(scopes: string[], calls: Call[]) {
  const joy = new JoyClient({
    baseUrl: "http://x",
    token: "t",
    fetch: (async (u: string | URL, init: RequestInit) => {
      const h = init.headers as Record<string, string>;
      const p = new URL(String(u)).pathname;
      calls.push({ m: init.method!, p, k: h["idempotency-key"], b: init.body ? JSON.parse(init.body as string) : undefined });
      if (p === "/api/goals") return json({ goals: [BACKUP, PHONE] });
      return json({ status: true, goal_id: "bk" });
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
const posts = (calls: Call[]) => calls.filter((c) => c.m === "POST");

describe("goal tools", () => {
  test("they need Change money", async () => {
    const { tools } = await connect(["money:read"], []);
    for (const t of ["money_goal_save", "money_goal_put_away", "money_goal_skip"]) expect(tools).not.toContain(t);
    const both = await connect(["money:read", "money:write"], []);
    for (const t of ["money_goal_save", "money_goal_put_away", "money_goal_skip"]) expect(both.tools).toContain(t);
  });

  test("save sends the goal whole, with only the new date changed", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    const res = await call("money_goal_save", { goal_id: "bk", target_date: "2028-03-30" });
    expect(res.isError).toBeFalsy();
    const c = posts(calls)[0]!;
    expect(c.p).toBe("/api/goals/update");
    expect(c.k).toBeTruthy();
    expect(c.b).toEqual({
      goal_id: "bk", name: "savings backup", kind: "custom", target_date: "2028-03-30", priority: 3, account_id: null,
      bucket: "needs", repeat_months: null, hold: "move", target_paise: 10_000_000, safety_net: true,
    });
  });

  test("a new target goes as typed; a want sends no safety net and refuses one", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    await call("money_goal_save", { goal_id: "ph", bucket: "wants", target_rupees: "80,000" });
    expect(posts(calls)[0]!.b).toMatchObject({ bucket: "wants", target: "80,000" });
    expect(posts(calls)[0]!.b).not.toHaveProperty("target_paise");
    expect(posts(calls)[0]!.b).not.toHaveProperty("safety_net");
    const res = await call("money_goal_save", { goal_id: "ph", bucket: "wants", safety_net: true });
    expect(res.isError).toBe(true);
    expect(posts(calls)).toHaveLength(1);
  });

  test("put away archives it; an unknown goal sends nothing", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    expect((await call("money_goal_put_away", { goal_id: "ph" })).content[0]!.text).toBe("Put away new iPhone.");
    expect(posts(calls).map((c) => [c.p, c.b])).toEqual([["/api/goals/archive", { goal_id: "ph" }]]);
    expect((await call("money_goal_put_away", { goal_id: "gone" })).isError).toBe(true);
    expect(posts(calls)).toHaveLength(1);
  });

  test("skip sends a later month when given, and this period when not", async () => {
    const calls: Call[] = [];
    const { call } = await connect(["money:read", "money:write"], calls);
    await call("money_goal_skip", { goal_id: "bk", skip: true, month: "2027-06" });
    await call("money_goal_skip", { goal_id: "bk", skip: false });
    expect(posts(calls).map((c) => c.b)).toEqual([{ goal_id: "bk", skip: true, month: "2027-06" }, { goal_id: "bk", skip: false }]);
    expect((await call("money_goal_skip", { goal_id: "bk", skip: true, month: "June" })).isError).toBe(true);
  });
});
