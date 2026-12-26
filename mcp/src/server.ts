import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import type { JoyClient } from "./client.ts";
import { tools } from "./tools.ts";
import { NEAR_PROMPT, nearSlips, type NearArgs } from "./near.ts";
import { registerCustomDates } from "./custom.ts";
import { registerDateGroups, rupees } from "./dates.ts";
import { registerQuery } from "./query.ts";
import { registerPayments } from "./payments.ts";
import { registerGoals } from "./goals.ts";
import { registerRestored } from "./restored.ts";
import { DATES, MONEY, allowed, prompt, tool, type Ctx } from "./register.ts";
import { CATEGORIES, SORT_INBOX_PROMPT, maskDigits, shortHash } from "./inbox.ts";

/** Every tool and prompt this token may use. `scopes` undefined (local stdio) offers all of them.
 * The cutover's set (money-first cutover D10): reads, a few keyed money writes, and the Dates writes,
 * plus the restored tools (restored.ts). Deleting a transaction stays the web app's. */
export function buildServer(client: JoyClient, scopes?: string[]): McpServer {
  const server = new McpServer({ name: "joy", version: "0.2.0" });
  const ctx: Ctx = { server, client, scopes };

  for (const t of tools)
    tool(ctx, t.name, { scopes: t.scopes, description: t.description, input: t.input }, (args) =>
      client.get(t.path(args), t.query?.(args)).then((data) => (t.shape ? t.shape(data) : data)),
    );

  registerPlanning(ctx);
  registerInbox(ctx);
  registerMoneyWrites(ctx);
  registerPayments(ctx);
  registerGoals(ctx);
  registerRestored(ctx);
  registerCustomDates(ctx);
  registerDateGroups(ctx);
  registerQuery(ctx);
  return server;
}

function registerPlanning(ctx: Ctx) {
  const { client } = ctx;
  tool(
    ctx,
    "dates_near",
    {
      scopes: DATES,
      description:
        "Slips that fit where I'll be: pass a station or area ('CSMT', 'Bandra', 'Churchgate', 'Thane'...). Returns a short list grouped as near (walkable), short_hop (a cab or train away) and anywhere, instead of the whole jar. Optional budget in rupees and a max duration in hours. Read-only.",
      input: {
        area: z.string().min(1).max(60),
        budget_rupees: z.number().int().min(0).optional(),
        max_hours: z.number().min(0.25).max(24).optional(),
        include_far: z.boolean().optional(),
        include_home: z.boolean().optional(),
        limit: z.number().int().min(1).max(40).optional(),
      },
    },
    async (args: NearArgs) => nearSlips(await client.get("/api/dates/slips"), args),
  );

  prompt(
    ctx,
    "plan_outing",
    DATES,
    {
      title: "Plan a day out from the slips",
      description: "Tell me where you'll be and when; I'll suggest itineraries from the jar.",
      argsSchema: { where: z.string().optional(), when: z.string().optional() },
    },
    ({ where, when }: { where?: string; when?: string }) => NEAR_PROMPT(where ?? "", when ?? ""),
  );

  tool(
    ctx,
    "money_can_i_spend",
    {
      scopes: MONEY,
      fallback: "Could not check that purchase.",
      description:
        "Before a purchase: can the person spend this amount (now, or in a later money month, or on an EMI) without breaking the plan? The same answer as the app's \"Can I afford it?\": whether it fits, what it would take if not, and Safe to Spend after it. Amounts in paise. Changes nothing.",
      input: {
        amount_paise: z.number().int().positive(),
        when: z.string().regex(/^\d{4}-\d{2}$/).optional(),
        emi_months: z.number().int().min(1).max(24).optional(),
        emi_rate_bps: z.number().int().min(0).max(6000).optional(),
        emi_fee_paise: z.number().int().min(0).optional(),
      },
    },
    async ({ amount_paise, when, emi_months, emi_rate_bps, emi_fee_paise }: { amount_paise: number; when?: string; emi_months?: number; emi_rate_bps?: number; emi_fee_paise?: number }) => {
      const pay = emi_months ? { mode: "emi", months: emi_months, rate_bps: emi_rate_bps ?? 0, fee_paise: emi_fee_paise ?? 0 } : { mode: "now" };
      const body = when === undefined ? { amount_paise, pay } : { amount_paise, pay, when };
      // A question, not a change: a fresh key each time so a later ask is answered afresh.
      return client.post("/api/plan/afford", body, `mcp-afford:${crypto.randomUUID()}`);
    },
  );
}

const dismissKey = (alertId: string) => `mcp-dismiss:${alertId}`.slice(0, 100);

/** The inbox of bank texts the parser missed: read them masked, run a cleaned-up copy through the
 * parser, clear them. */
function registerInbox(ctx: Ctx) {
  const { client } = ctx;
  const canClear = allowed(ctx, ["inbox:write"]);

  tool(
    ctx,
    "money_unrecognized",
    {
      scopes: MONEY,
      description:
        "Bank texts from the last 30 days that joy's parser could not read, newest first. Numbers of 8 digits or more are masked to the last 4. Read-only.",
    },
    async () => {
      const inbox = (await client.get("/api/ingest/unrecognized")) as {
        count: number;
        items: { text: string }[];
      };
      return { count: inbox.count, items: inbox.items.map((i) => ({ ...i, text: maskDigits(i.text) })) };
    },
  );

  tool(
    ctx,
    "money_dismiss_unrecognized",
    {
      scopes: ["inbox:write"],
      write: true,
      destructive: true,
      fallback: "Could not clear it.",
      description:
        "Clear one text from the unrecognised inbox: it is not a transaction (an OTP, a promo), or it was added already. Ask the person first.",
      input: { alert_id: z.string().min(1).max(80) },
    },
    async ({ alert_id }: { alert_id: string }) => {
      await client.post("/api/ingest/unrecognized/dismiss", { alert_id }, dismissKey(alert_id));
      return "Cleared from the inbox.";
    },
  );

  tool(
    ctx,
    "money_parse_text",
    {
      scopes: ["money:write"],
      write: true,
      fallback: "Could not parse it.",
      description:
        "Run joy's own bank-text parser on one message (say a cleaned-up copy of an unrecognised text). If it reads it, the transaction is saved with the card or account matched, exactly as if the phone had forwarded it; the answer says created, duplicate or unrecognized. Sending the same text again does nothing. Pass alert_id (from money_unrecognized) to clear that alert from the inbox, which happens only when the answer is created: a duplicate or unrecognized answer leaves it for the person. Ask the person first.",
      input: { text: z.string().min(1).max(2000), alert_id: z.string().min(1).max(80).optional() },
    },
    async ({ text, alert_id }: { text: string; alert_id?: string }) => {
      // Keyed on the alert too: two alerts with the same text (two identical real spends) are two
      // parses, so the second never replays the first's `created` and clears itself with no payment.
      const key = `mcp-parse:${await shortHash(alert_id === undefined ? text : `${alert_id}\n${text}`)}`;
      const res = (await client.post("/api/ingest/parse", { text }, key)) as { status?: string };
      if (!alert_id) return res;
      // Only a new transaction means the alert is done with: a duplicate may be a different
      // payment the parser matched to an old one, so the person decides (T6-I2).
      let note: string;
      if (res.status !== "created") note = `Parsed: ${res.status ?? "unknown"}. The alert stays in the inbox.`;
      else if (!canClear) note = "Parsed: created. This token can't clear the inbox, so the alert stays in the inbox until it expires.";
      else
        note = await client.post("/api/ingest/unrecognized/dismiss", { alert_id }, dismissKey(alert_id)).then(
          () => "Parsed: created. The alert is cleared from the inbox.",
          () => "Parsed: created. The alert could not be cleared, so it stays in the inbox; clear it with money_dismiss_unrecognized.",
        );
      return { ...res, inbox: note };
    },
  );

  prompt(
    ctx,
    "sort_inbox",
    ["money:read", "money:write", "inbox:write"],
    {
      title: "Sort the bank texts joy could not read",
      description: "Run the unrecognised-alert inbox through joy's parser, with your yes before anything is added.",
    },
    () => SORT_INBOX_PROMPT,
  );
}

function registerMoneyWrites(ctx: Ctx) {
  const { client } = ctx;

  tool(
    ctx,
    "money_set_category",
    {
      scopes: ["money:write"],
      write: true,
      fallback: "Could not change that transaction's category.",
      description:
        "Set the category of one transaction (a txn_id from money_transactions), even one already tagged. It is the same correction as picking a category in the app: the row is locked so imports never overwrite it, and the payee is remembered for the next text or statement. remember=true also re-tags that payee's other untagged rows. Ask the person first.",
      input: {
        txn_id: z.string().min(1).max(80),
        category: z.enum(CATEGORIES).exclude(["uncategorized"]),
        remember: z.boolean().optional(),
      },
    },
    async ({ txn_id, category, remember }: { txn_id: string; category: string; remember?: boolean }) => {
      // Not keyed by its arguments: food, then dates, then food again must apply the third time.
      const res = (await client.post("/api/ingest/transactions/update", { txn_id, category, remember: !!remember }, `mcp-category:${crypto.randomUUID()}`)) as {
        recategorized?: number;
      };
      const more = res.recategorized ? ` ${res.recategorized} other untagged row(s) of that payee too.` : "";
      return `Set ${txn_id} to ${category}.${more}`;
    },
  );

  tool(
    ctx,
    "money_set_balance",
    {
      scopes: ["money:write"],
      write: true,
      fallback: "Could not set that balance.",
      description:
        "Set what an account or the cash wallet holds now (an account_id from money_accounts; rupees as counted, '4,555' or '0'): 'I have 800 in my wallet'. It becomes the balance from now, as typing it in the app does; joy turns the rupees into paise itself. Ask the person first.",
      input: {
        account_id: z.string().min(1).max(80),
        balance_rupees: z.string().min(1).max(24),
      },
    },
    async ({ account_id, balance_rupees }: { account_id: string; balance_rupees: string }) => {
      // Not keyed by its arguments: 800, then 500, then 800 again must apply the third time.
      const res = (await client.post("/api/account/update_balance", { account_id, balance: balance_rupees }, `mcp-balance:${crypto.randomUUID()}`)) as {
        account_name?: string;
        balance_paise?: number;
      };
      return `Set ${res.account_name ?? account_id} to ${rupees(res.balance_paise ?? 0)}.`;
    },
  );

  tool(
    ctx,
    "money_set_transfer_purpose",
    {
      scopes: ["money:write"],
      write: true,
      fallback: "Could not change what that transfer was for.",
      description:
        "Say what one credit into the reserve (a txn_id from money_transfers_in) was for: savings, card, or none (not a transfer of mine, e.g. a gift). It replaces joy's split and moves Safe to Spend and the plan with it. Ask the person first.",
      input: {
        txn_id: z.string().min(1).max(80),
        purpose: z.enum(["savings", "card", "none"]),
      },
    },
    async ({ txn_id, purpose }: { txn_id: string; purpose: string }) =>
      // Not keyed by its arguments: card, then savings, then card again must apply the third time.
      client.post("/api/moves/purpose", { txn_id, purpose }, `mcp-purpose:${crypto.randomUUID()}`),
  );
}
