import { expect, test } from "bun:test";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { JoyClient } from "./client.ts";
import { rupees } from "./dates.ts";
import { shortHash } from "./inbox.ts";
import { buildServer } from "./server.ts";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

type Call = { m: string; p: string; k?: string; b?: any };

async function connect(answer: (c: Call) => Response, scopes = ["dates:read", "dates:write"]) {
  const calls: Call[] = [];
  const joy = new JoyClient({
    baseUrl: "http://x",
    token: "t",
    fetch: (async (u: string | URL, init: RequestInit) => {
      const h = init.headers as Record<string, string>;
      const c = {
        m: init.method!,
        p: new URL(String(u)).pathname,
        k: h["idempotency-key"],
        b: init.body ? JSON.parse(init.body as string) : undefined,
      };
      calls.push(c);
      return answer(c);
    }) as any,
  });
  const [a, b] = InMemoryTransport.createLinkedPair();
  await buildServer(joy, scopes).connect(a);
  const mcp = new Client({ name: "t", version: "0" });
  await mcp.connect(b);
  const call = async (name: string, args: Record<string, unknown>) =>
    (await mcp.callTool({ name, arguments: args })) as { isError?: boolean; content: { text: string }[] };
  return { call, calls, mcp };
}

const confirmed = (o: Partial<{ history_id: number; total_paise: number; linked: number; replaced_cost_paise: number | null }> = {}) =>
  json({ history_id: 11, total_paise: 125050, linked: 2, replaced_cost_paise: null, ...o });

test("rupees: integer paise shown as rupees, paise only when there are some", () => {
  expect(rupees(125050)).toBe("₹1,250.50");
  expect(rupees(120000)).toBe("₹1,200");
  expect(rupees(5)).toBe("₹0.05");
  expect(rupees(1000000000)).toBe("₹1,00,00,000");
});

test("dates_create_custom posts the confirm path with the hashed key, the same key for the same ask", async () => {
  const { call, calls } = await connect(() => confirmed());
  const args = { title: "Dinner at CAFE EXAMPLE", on: "2026-12-05", txn_ids: ["t1", "t2"] };
  const r = await call("dates_create_custom", args);
  await call("dates_create_custom", args);
  expect(r.isError).toBeFalsy();
  const body = { title: "Dinner at CAFE EXAMPLE", on: "2026-12-05", txn_ids: ["t1", "t2"] };
  expect(calls[0]).toEqual({ m: "POST", p: "/api/dates/groups/confirm", k: `mcp-group:${await shortHash(JSON.stringify(body))}`, b: body });
  expect(calls[1].k).toBe(calls[0].k);
  expect(r.content[0].text).toBe('Kept "Dinner at CAFE EXAMPLE" on 2026-12-05: 2 payments, ₹1,250.50');
});

test("dates_create_custom passes a place, and a different ask gets a different key", async () => {
  const { call, calls } = await connect(() => confirmed({ linked: 1, total_paise: 50000 }));
  const r = await call("dates_create_custom", { title: "A walk", on: "2026-12-06", place: "Example Park", txn_ids: ["t3"] });
  await call("dates_create_custom", { title: "A walk", on: "2026-12-06", txn_ids: ["t3"] });
  expect(calls[0].b).toEqual({ title: "A walk", on: "2026-12-06", place: "Example Park", txn_ids: ["t3"] });
  expect(calls[1].b).toEqual({ title: "A walk", on: "2026-12-06", txn_ids: ["t3"] });
  expect(calls[0].k).not.toBe(calls[1].k);
  expect(r.content[0].text).toBe('Kept "A walk" on 2026-12-06: 1 payment, ₹500');
});

test("dates_create_custom needs at least one payment and a day; nothing reaches the server otherwise", async () => {
  const { call, calls } = await connect(() => confirmed());
  expect((await call("dates_create_custom", { title: "x", on: "2026-12-05", txn_ids: [] })).isError).toBe(true);
  expect((await call("dates_create_custom", { title: "x", txn_ids: ["t1"] })).isError).toBe(true);
  expect((await call("dates_create_custom", { title: "x", on: "5 Dec", txn_ids: ["t1"] })).isError).toBe(true);
  expect(calls).toEqual([]);
});

test("dates_link_transactions requires a payment and posts {history_id, txn_ids}", async () => {
  const { call, calls } = await connect(() => confirmed({ linked: 2, total_paise: 300000 }));
  expect((await call("dates_link_transactions", { history_id: 11, txn_ids: [] })).isError).toBe(true);
  expect(calls).toEqual([]);
  const r = await call("dates_link_transactions", { history_id: 11, txn_ids: ["t1", "t2"] });
  const body = { history_id: 11, txn_ids: ["t1", "t2"] };
  expect(calls).toEqual([{ m: "POST", p: "/api/dates/groups/confirm", k: `mcp-group:${await shortHash(JSON.stringify(body))}`, b: body }]);
  expect(r.content[0].text).toBe("Linked 2 payments to date 11: it now costs ₹3,000.");
});

test("dates_link_transactions says when it replaced a cost someone typed", async () => {
  const { call } = await connect(() => confirmed({ linked: 1, total_paise: 80000, replaced_cost_paise: 100000 }));
  const r = await call("dates_link_transactions", { history_id: 11, txn_ids: ["t1"] });
  expect(r.content[0].text).toBe("Linked 1 payment to date 11: it now costs ₹800. This replaces the ₹1,000 typed for it.");
});

test("a sealed or someone else's date stays a plain not-found, and a refusal shows joy's message", async () => {
  const { call } = await connect((c) =>
    c.b?.history_id === 404 ? json({}, 404) : json({ code: "conflict", field: null, message: "Already part of another date." }, 409),
  );
  expect((await call("dates_link_transactions", { history_id: 404, txn_ids: ["t1"] })).content[0].text).toBe("Not found.");
  const r = await call("dates_create_custom", { title: "x", on: "2026-12-05", txn_ids: ["t1"] });
  expect(r.isError).toBe(true);
  expect(r.content[0].text).toBe("Already part of another date.");
});

test("dates_groups reads the groups; the write tools say to ask first", async () => {
  const { call, calls, mcp } = await connect(() => json({ groups: [] }));
  expect((await call("dates_groups", {})).content[0].text).toContain("groups");
  expect(calls.map((c) => `${c.m} ${c.p}`)).toEqual(["GET /api/dates/groups"]);
  const listed = (await mcp.listTools()).tools;
  for (const name of ["dates_create_custom", "dates_link_transactions"]) {
    const t = listed.find((x) => x.name === name)!;
    expect(t.description!.endsWith("Ask the person first.")).toBe(true);
    expect(t.annotations?.readOnlyHint).toBe(false);
  }
  expect(listed.find((x) => x.name === "dates_groups")!.description).toContain("UPI note");
});
