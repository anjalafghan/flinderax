import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import type { JoyClient } from "./client.ts";
import { tools } from "./tools.ts";
import { NEAR_PROMPT, nearSlips, type NearArgs } from "./near.ts";
import { registerCustomDates } from "./custom.ts";
import { registerQuery } from "./query.ts";
import { BOTH, DATES, MONEY, allowed, prompt, tool, type Ctx } from "./register.ts";
import {
  CATEGORIES,
  SORT_INBOX_PROMPT,
  maskDigits,
  rupeesToPaise,
  shortHash,
  txnKey,
  type NewTxn,
} from "./inbox.ts";

/** Every tool and prompt this token may use. `scopes` undefined (local stdio) offers all of them. */
export function buildServer(client: JoyClient, scopes?: string[]): McpServer {
  const server = new McpServer({ name: "joy", version: "0.1.0" });
  const ctx: Ctx = { server, client, scopes };

  for (const t of tools)
    tool(ctx, t.name, { scopes: t.scopes, description: t.description, input: t.input }, (args) =>
      client.get(t.path(args), t.query?.(args)),
    );

  registerPlanning(ctx);
  registerInbox(ctx);
  registerCustomDates(ctx);
  registerAnalysis(ctx);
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
    "pace_status",
    {
      scopes: BOTH,
      description:
        "Compare this month's money spending and Dates spending with the pace so far. Reports ahead, on pace, or behind; amounts are paise.",
      fallback: "Could not check this month's pace.",
    },
    async () => {
      const b = (await client.get("/api/brief")) as {
        as_of: string;
        money_allowance_this_month_paise: number;
        money_spent_this_month_paise: number;
        dates_budget_this_month_paise: number | null;
        dates_spent_this_month_paise: number;
      };
      return {
        money: pace(b.as_of, b.money_spent_this_month_paise, b.money_allowance_this_month_paise),
        dates: pace(b.as_of, b.dates_spent_this_month_paise, b.dates_budget_this_month_paise),
      };
    },
  );
}

/** Spending against a straight-line share of the month's budget up to `asOf` (YYYY-MM-DD). */
export function pace(asOf: string, spent: number, budget: number | null) {
  if (budget === null) return { status: "no_budget", spent_paise: spent, expected_by_today_paise: null };
  const [year, month, day] = asOf.split("-").map(Number);
  const days = new Date(year, month, 0).getDate();
  const expected = Math.floor((budget * day) / days);
  return { status: paceStatus(spent, expected), spent_paise: spent, expected_by_today_paise: expected };
}

function paceStatus(spent: number, expected: number): "ahead" | "behind" | "on_pace" {
  if (spent > expected) return "ahead";
  if (spent < expected) return "behind";
  return "on_pace";
}

const dismissKey = (alertId: string) => `mcp-dismiss:${alertId}`.slice(0, 100);

/** The inbox of bank texts the parser missed: read them masked, post what they say, clear them. */
function registerInbox(ctx: Ctx) {
  const { client } = ctx;
  const canClear = allowed(ctx, ["inbox:write"]);

  tool(
    ctx,
    "money_unrecognized",
    {
      scopes: MONEY,
      description:
        "Bank texts from the last 30 days that joy's parser could not read, newest first, so they can be turned into transactions by hand. Numbers of 8 digits or more are masked to the last 4. Read-only.",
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
    "money_add_transaction",
    {
      scopes: ["money:write"],
      write: true,
      fallback: "Could not add the transaction.",
      description:
        "Add one transaction (source 'manual'). Give the amount in rupees as written (\"1,250.50\"); it is turned into paise exactly. Pass alert_id when it comes from money_unrecognized: calling again with the same alert_id never adds it twice, and the alert is cleared once the transaction is saved (when the token may clear the inbox). Typed by hand, identical calls also add once; for two real, identical spends on one day pass occurrence 2. Say what paid when the person says it: account_id (money_accounts; \"by GPay\" is usually their spending account, cash is the cash wallet) moves that balance, card_id (query: SELECT card_id, card_name, last_4_digits FROM cards) moves that card's dues; leave both out when unknown. Ask the person before calling this.",
      input: {
        occurred_on: z.string().regex(/^\d{4}-\d{2}-\d{2}$/),
        direction: z.enum(["debit", "credit"]),
        amount_rupees: z.string().min(1).max(24),
        merchant: z.string().max(120).optional(),
        category: z.enum(CATEGORIES).optional(),
        alert_id: z.string().min(1).max(80).optional(),
        occurrence: z.number().int().min(1).max(50).optional(),
        account_id: z.string().min(1).max(80).optional(),
        card_id: z.string().min(1).max(80).optional(),
      },
    },
    async (t: NewTxn) => {
      const amount_paise = rupeesToPaise(t.amount_rupees);
      const body = {
        occurred_on: t.occurred_on,
        direction: t.direction,
        amount_paise,
        merchant: t.merchant,
        category: t.category ?? "uncategorized",
        account_id: t.account_id,
        card_id: t.card_id,
      };
      const saved = (await client.post("/api/ingest/transactions/create", body, await txnKey(t, amount_paise))) as {
        txn_id?: string;
      };
      let note = "";
      if (t.alert_id && !canClear) {
        note = " This token can't clear the inbox, so the alert stays until it expires (adding it again does nothing).";
      } else if (t.alert_id) {
        note = await client
          .post("/api/ingest/unrecognized/dismiss", { alert_id: t.alert_id }, dismissKey(t.alert_id))
          .then(
            () => " The alert is cleared from the inbox.",
            () => " The alert could not be cleared; dismiss it with money_dismiss_unrecognized.",
          );
      }
      return `Added (txn ${saved.txn_id ?? "unknown"}, ${amount_paise} paise).${note}`;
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
    "money_categorize_payee",
    {
      scopes: ["money:write"],
      write: true,
      fallback: "Could not tag that payee.",
      description:
        "Give every untagged row of one payee (as money_uncategorized_payees or money_transactions names it) a category. Only blanks are filled: rows already tagged, or locked by a hand correction, are left alone. remember=true also saves a rule so future texts and statements from that payee come in tagged. Answers how many rows changed. Ask the person first.",
      input: {
        payee: z.string().min(1).max(120),
        category: z.enum(CATEGORIES).exclude(["uncategorized"]),
        remember: z.boolean().optional(),
      },
    },
    async ({ payee, category, remember }: { payee: string; category: string; remember?: boolean }) => {
      // Keyed by the day too: a retry today is done once, but tagging the same payee again tomorrow
      // (after new rows arrived) is a fresh request rather than a replay of today's answer.
      const day = new Date().toISOString().slice(0, 10);
      const key = `mcp-payee:${await shortHash(`${day}|${payee.trim().toLowerCase()}|${category}|${remember ? 1 : 0}`)}`;
      const res = (await client.post("/api/ingest/payees/categorize", { payee, category, remember: !!remember }, key)) as {
        updated?: number;
      };
      return `Tagged ${res.updated ?? 0} row(s) of ${payee} as ${category}.${remember ? " Remembered for future imports." : ""}`;
    },
  );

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
    "money_fix_transaction",
    {
      scopes: ["money:write"],
      write: true,
      fallback: "Could not change that transaction.",
      description:
        "Correct the amount (rupees as written, \"350\") or the day of one transaction the person typed in by hand (source 'manual', a txn_id from money_transactions): \"actually 350, not 530\". A row from the bank keeps the bank's figures and is refused. If it was paid from an account, that balance moves by the difference. Ask the person first.",
      input: {
        txn_id: z.string().min(1).max(80),
        amount_rupees: z.string().min(1).max(24).optional(),
        occurred_on: z.string().regex(/^\d{4}-\d{2}-\d{2}$/).optional(),
      },
    },
    async ({ txn_id, amount_rupees, occurred_on }: { txn_id: string; amount_rupees?: string; occurred_on?: string }) => {
      if (!amount_rupees && !occurred_on) return "Nothing to change: give amount_rupees or occurred_on.";
      const amount_paise = amount_rupees ? rupeesToPaise(amount_rupees) : undefined;
      // Not keyed by its arguments: 350, then 530, then 350 again must apply the third time.
      await client.post("/api/ingest/transactions/update", { txn_id, amount_paise, occurred_on }, `mcp-fix:${crypto.randomUUID()}`);
      return `Changed ${txn_id}${amount_paise !== undefined ? ` to ${amount_paise} paise` : ""}${occurred_on ? ` on ${occurred_on}` : ""}.`;
    },
  );

  tool(
    ctx,
    "money_delete_transaction",
    {
      scopes: ["money:write"],
      write: true,
      destructive: true,
      fallback: "Could not delete that transaction.",
      description:
        "Delete one transaction (a txn_id from money_transactions): a hand entry typed twice, or one that never happened. A hand entry paid from an account puts that balance back; an ATM withdrawal takes its cash back out of the wallet. It can't be undone, so say which row (payee, amount, day) and ask the person first.",
      input: { txn_id: z.string().min(1).max(80) },
    },
    async ({ txn_id }: { txn_id: string }) => {
      // Keyed by the row: deleting it twice is done once.
      await client.post("/api/ingest/transactions/delete", { txn_id }, `mcp-delete:${txn_id}`);
      return `Deleted ${txn_id}.`;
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
        "Set what an account or the cash wallet holds now (an account_id from money_accounts; rupees as counted, '4,555' or '0'): 'I have 800 in my wallet'. It becomes the balance from today, as typing it in the app does. Ask the person first.",
      input: {
        account_id: z.string().min(1).max(80),
        balance_rupees: z.string().min(1).max(24),
      },
    },
    async ({ account_id, balance_rupees }: { account_id: string; balance_rupees: string }) => {
      const balance_paise = /^\s*₹?\s*0+(\.0+)?\s*$/.test(balance_rupees) ? 0 : rupeesToPaise(balance_rupees);
      // Not keyed by its arguments: 800, then 500, then 800 again must apply the third time.
      await client.post("/api/account/update_balance", { account_id, balance_paise }, `mcp-balance:${crypto.randomUUID()}`);
      return `Set ${account_id} to ${balance_paise} paise.`;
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
        "Say what one credit into the reserve (a txn_id from money_transfers_in) was for: savings, card, or none (not a transfer of mine, e.g. a gift). It replaces joy's split and moves the safe-to-spend and \"Do this\" numbers with it. Ask the person first.",
      input: {
        txn_id: z.string().min(1).max(80),
        purpose: z.enum(["savings", "card", "none"]),
      },
    },
    async ({ txn_id, purpose }: { txn_id: string; purpose: string }) =>
      // Not keyed by its arguments: card, then savings, then card again must apply the third time.
      client.post("/api/moves/purpose", { txn_id, purpose }, `mcp-purpose:${crypto.randomUUID()}`),
  );

  tool(
    ctx,
    "money_can_i_spend",
    {
      scopes: ["money:read"],
      fallback: "Could not check that purchase.",
      description:
        "Before a purchase: can the person spend this amount now (or on an EMI) without breaking the plan? Uses the same Safe to Spend and 12-month projection as the app's \"Can I afford it?\". The answer is yes, yes_from_savings, wait or no, with reasons, Safe to Spend after it, and for an EMI the monthly cost and the extra it costs. Changes nothing.",
      input: {
        amount_paise: z.number().int().positive(),
        emi_months: z.number().int().min(1).max(60).optional(),
        emi_rate_bps: z.number().int().min(0).max(6000).optional(),
        emi_fee_paise: z.number().int().min(0).optional(),
      },
    },
    async ({ amount_paise, emi_months, emi_rate_bps, emi_fee_paise }: { amount_paise: number; emi_months?: number; emi_rate_bps?: number; emi_fee_paise?: number }) => {
      const pay = emi_months ? { mode: "emi", months: emi_months, rate_bps: emi_rate_bps ?? 0, fee_paise: emi_fee_paise ?? 0 } : { mode: "now" };
      // A question, not a change: a fresh key each time so a later ask is answered afresh.
      return client.post("/api/plan/afford", { amount_paise, pay }, `mcp-afford:${crypto.randomUUID()}`);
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
        "Run joy's own bank-text parser on one message (say a cleaned-up copy of an unrecognised text). If it reads it, the transaction is saved with the card or account matched, exactly as if the phone had forwarded it; the answer says created, duplicate or unrecognized. Sending the same text again does nothing. Ask the person first.",
      input: { text: z.string().min(1).max(2000) },
    },
    async ({ text }: { text: string }) =>
      client.post("/api/ingest/parse", { text }, `mcp-parse:${await shortHash(text)}`),
  );

  prompt(
    ctx,
    "sort_inbox",
    ["money:read", "money:write", "inbox:write"],
    {
      title: "Sort the bank texts joy could not read",
      description: "Turn the unrecognised-alert inbox into transactions, with your yes before anything is added.",
    },
    () => SORT_INBOX_PROMPT,
  );
}

function registerAnalysis(ctx: Ctx) {
  tool(
    ctx,
    "save_analysis",
    {
      scopes: ["analysis:write"],
      write: true,
      fallback: "Could not save.",
      description:
        "Save a written analysis to the joy app, where it shows on the Review page. Title up to 120 characters, body up to 20,000 characters of plain text (no HTML). Write it in rupees, not paise.",
      input: { title: z.string().min(1).max(120), body: z.string().min(1).max(20000) },
    },
    async ({ title, body }: { title: string; body: string }) => {
      // Keyed on the content: sending the same report twice stores it once.
      const key = `mcp-analysis:${await shortHash(`${title}\n${body}`)}`;
      const saved = (await ctx.client.post("/api/analyses", { title, body, source: "claude" }, key)) as { id?: string };
      return `Saved. It is now on the Review page (id ${saved.id ?? "unknown"}).`;
    },
  );

  // It reads the export (both scopes) and saves (analysis:write).
  prompt(
    ctx,
    "analyse_money",
    [...BOTH, "analysis:write"],
    {
      title: "Analyse my money and save it to the app",
      description: "Read the full export and the forecast, find what matters, and save a short report to the Review page.",
      argsSchema: { focus: z.string().optional() },
    },
    ({ focus }: { focus?: string }) => analysePrompt(focus),
  );
}

export function analysePrompt(focus?: string): string {
  return [
    "Analyse my money in joy and save what you find.",
    focus ? `Focus on: ${focus}.` : "",
    "1. Read the analyses already saved first (query: SELECT title, body, created_on FROM analyses ORDER BY created_on DESC), so you don't repeat an earlier report.",
    "2. Call query_schema, then use query (SQL over the full history) for the numbers, and money_forecast and the commitments table for what is ahead.",
    "3. Let SQL do the arithmetic (amounts are integer paise; 100 paise = 1 rupee). Show the figures you rely on, and say so when the data is too thin to conclude.",
    "4. Find: where spending changed and why, recurring leaks, what the next few months look like against commitments and income, and one to three concrete actions. Weigh them against my goals (a wedding, one child).",
    "5. Call save_analysis once with a plain-text report: a short title and a body of a few short sections. Use rupees. No HTML.",
    "Do not change anything else. Do not reveal my partner's private answers or any sealed surprise.",
  ]
    .filter(Boolean)
    .join("\n");
}
