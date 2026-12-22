// The connector tools the rebuild had dropped, restored (batch C): typing in and fixing a
// transaction, tagging untagged spending by payee, the daily brief (Today), the month review and
// the dates coming up. Writes need "Change money" (money:write), are keyed so a retry is done once,
// and the server audits each one. Amounts typed in rupees go to the server as typed: it alone turns
// them into paise.
import { z } from "zod";
import { allowed, BOTH, DATES, MONEY, tool, type Ctx } from "./register.ts";
import { CATEGORIES, shortHash } from "./inbox.ts";

const WRITE = ["money:write"];
const day = z.string().regex(/^\d{4}-\d{2}-\d{2}$/);

interface NewTxn {
  occurred_on: string;
  direction: "debit" | "credit";
  amount_rupees: string;
  merchant?: string;
  category: string;
  account_id?: string;
  card_id?: string;
  alert_id?: string;
  occurrence?: number;
  add_anyway?: boolean;
}

/** Today in India (`2026-12-16`). */
export const todayInIndia = (now: Date) => new Date(now.getTime() + 330 * 60_000).toISOString().slice(0, 10);

interface KeptItem {
  id: number;
  sealed: boolean;
  title: string;
  place: string;
  day: string;
  planned_label: string;
  hints: string[];
}

/** Kept dates from `today` to `days` ahead, soonest first, as the kept list shows them to this
 * person (a surprise sealed for them stays sealed: the server already blanked it). */
export function upcomingKept(kept: { months?: { items?: KeptItem[] }[] }, today: string, days: number) {
  const last = new Date(`${today}T00:00:00Z`);
  last.setUTCDate(last.getUTCDate() + days);
  const until = last.toISOString().slice(0, 10);
  return (kept.months ?? [])
    .flatMap((m) => m.items ?? [])
    .filter((k) => k.day >= today && k.day <= until)
    .sort((a, b) => (a.day === b.day ? a.id - b.id : a.day < b.day ? -1 : 1))
    .map((k) => ({ history_id: k.id, day: k.day, when: k.planned_label, title: k.title, place: k.place, sealed: k.sealed, hints: k.hints }));
}

export function registerRestored(ctx: Ctx) {
  const { client } = ctx;
  const canClear = allowed(ctx, ["inbox:write"]);

  tool(
    ctx,
    "money_add_transaction",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not add the transaction.",
      description:
        "Add one transaction typed by hand (source 'manual', its category locked). Give the amount in rupees as written (\"1,250.50\"); joy turns it into paise. Say what paid when the person says it: account_id (money_accounts; a cash account moves its balance) or card_id (money_cards; a record only, the card's statement confirms it). A bank, FD or RD account is refused: its statement will bring the row. With neither, it goes on the only cash account. Pass alert_id when it comes from money_unrecognized: the alert is cleared once it is saved. A hand entry's category is locked, so always give one (ask the person if unsure). Identical calls add once: for two real identical spends on one day, or to add again one deleted in the app today, pass occurrence 2. joy refuses one that looks like a payment already here: add_anyway true only when joy said it is already here and the person says both are real. Ask the person before calling this.",
      input: {
        occurred_on: day,
        direction: z.enum(["debit", "credit"]),
        amount_rupees: z.string().min(1).max(24),
        merchant: z.string().max(120).optional(),
        category: z.enum(CATEGORIES).exclude(["uncategorized"]),
        account_id: z.string().min(1).max(80).optional(),
        card_id: z.string().min(1).max(80).optional(),
        alert_id: z.string().min(1).max(80).optional(),
        occurrence: z.number().int().min(1).max(50).optional(),
        add_anyway: z.boolean().optional(),
      },
    },
    async (t: NewTxn) => {
      const body: Record<string, unknown> = { occurred_on: t.occurred_on, direction: t.direction, amount: t.amount_rupees };
      if (t.merchant !== undefined) body.merchant = t.merchant;
      body.category = t.category;
      if (t.account_id !== undefined) body.account_id = t.account_id;
      if (t.card_id !== undefined) body.card_id = t.card_id;
      // Keyed by what it says (and the alert), so a retry or a second identical call adds once.
      const words = [t.alert_id ?? "", t.occurred_on, t.direction, t.amount_rupees.replace(/[,\s₹]/g, ""), (t.merchant ?? "").trim().toLowerCase(), t.account_id ?? "", t.card_id ?? "", t.occurrence ?? 1, ...(t.add_anyway ? ["anyway"] : [])];
      const saved = (await client.post("/api/ingest/transactions/create", body, `mcp-add:${await shortHash(words.join("|"))}`, t.add_anyway || (t.occurrence ?? 1) > 1)) as { txn_id?: string };
      const done = `Added ${saved.txn_id ?? "the transaction"}.`;
      if (!t.alert_id) return done;
      if (!canClear) return `${done} This token can't clear the inbox, so the alert stays until it expires.`;
      return client.post("/api/ingest/unrecognized/dismiss", { alert_id: t.alert_id }, `mcp-dismiss:${t.alert_id}`.slice(0, 100)).then(
        () => `${done} The alert is cleared from the inbox.`,
        () => `${done} The alert could not be cleared; clear it with money_dismiss_unrecognized.`,
      );
    },
  );

  tool(
    ctx,
    "money_fix_transaction",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not change that transaction.",
      description:
        "Correct one transaction (a txn_id from money_transactions): its amount (rupees as written, \"350\") or day, only on a row typed in by hand (a bank's row keeps the bank's figures and is refused); its payee name; or its category (locked, and remembered for the payee, as picking it in the app). If a hand entry was paid from an account, that balance moves by the difference. Ask the person first.",
      input: {
        txn_id: z.string().min(1).max(80),
        amount_rupees: z.string().min(1).max(24).optional(),
        occurred_on: day.optional(),
        payee: z.string().min(1).max(120).optional(),
        category: z.enum(CATEGORIES).exclude(["uncategorized"]).optional(),
      },
    },
    async ({ txn_id, amount_rupees, occurred_on, payee, category }: { txn_id: string; amount_rupees?: string; occurred_on?: string; payee?: string; category?: string }) => {
      if (!amount_rupees && !occurred_on && !payee && !category) return "Nothing to change: give amount_rupees, occurred_on, payee or category.";
      const body: Record<string, unknown> = { txn_id };
      // As typed: the server turns the rupees into paise.
      if (amount_rupees) body.amount = amount_rupees;
      if (occurred_on) body.occurred_on = occurred_on;
      if (payee) body.merchant = payee;
      if (category) body.category = category;
      // Not keyed by its arguments: 350, then 530, then 350 again must apply the third time.
      await client.post("/api/ingest/transactions/update", body, `mcp-fix:${crypto.randomUUID()}`);
      return `Changed ${txn_id}.`;
    },
  );

  tool(
    ctx,
    "money_uncategorized_payees",
    {
      scopes: MONEY,
      description:
        "Payees with untagged spending, biggest first: how many rows, how much (paise), the last date, a suggested category when joy has one, and a sample narration (long reference numbers masked). Rows locked by a hand correction are left out. Defaults: the last 365 days, 40 payees. Read-only.",
      input: { days: z.number().int().min(1).max(3650).optional(), limit: z.number().int().min(1).max(200).optional() },
    },
    async ({ days, limit }: { days?: number; limit?: number }) => client.get("/api/ingest/payees", { status: "uncategorized", days, limit }),
  );

  tool(
    ctx,
    "money_categorize_payee",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not tag that payee.",
      description:
        "Give one payee's untagged spending (as money_uncategorized_payees names it, with the same days it was listed with) a category: exactly the debits that list counted. Rows already tagged, locked by a hand correction, credits and older rows are left alone. Office travel and transfer can't be given this way. remember=true also keeps a rule so the payee's next texts and statement lines come in tagged. Answers how many rows changed. Ask the person first.",
      input: {
        payee: z.string().min(1).max(120),
        // Office travel and transfers are filed one row at a time in the app (the server refuses them).
        category: z.enum(CATEGORIES).exclude(["uncategorized", "office_travel", "transfer"]),
        remember: z.boolean().optional(),
        days: z.number().int().min(1).max(3650).optional(),
      },
    },
    async ({ payee, category, remember, days }: { payee: string; category: string; remember?: boolean; days?: number }) => {
      // Keyed by the day too: a retry today is done once; tagging again tomorrow (new rows) is fresh.
      const key = `mcp-payee:${await shortHash(`${todayInIndia(new Date())}|${payee.trim().toLowerCase()}|${category}|${remember ? 1 : 0}|${days ?? ""}`)}`;
      const body = days === undefined ? { payee, category, remember: !!remember } : { payee, category, remember: !!remember, days };
      const res = (await client.post("/api/ingest/payees/categorize", body, key)) as { updated?: number };
      return `Tagged ${res.updated ?? 0} row(s) of ${payee} as ${category}.${remember ? " Remembered for future imports." : ""}`;
    },
  );

  tool(
    ctx,
    "money_payee_rule",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not change that payee.",
      description:
        "Change how joy files new payments to a payee it already remembers (pattern exactly as in the query tool's merchant_rules table). category as the app files it, or uncategorized to leave each one for the person to tag; up_to_rupees '200' files only payments up to that amount (left out: any amount). Past payments stay as they are. Ask the person first.",
      input: {
        pattern: z.string().min(1).max(200),
        category: z.enum(CATEGORIES),
        up_to_rupees: z.string().min(1).max(24).optional(),
      },
    },
    async ({ pattern, category, up_to_rupees }: { pattern: string; category: string; up_to_rupees?: string }) => {
      await client.post("/api/ingest/rules/set", { pattern, category, up_to: up_to_rupees ?? "" }, `mcp-rule:${crypto.randomUUID()}`);
      return category === "uncategorized" ? `${pattern}: left for the person to tag.` : `${pattern}: ${category}${up_to_rupees ? ` up to ₹${up_to_rupees}` : ""} from now on.`;
    },
  );

  tool(
    ctx,
    "get_brief",
    {
      scopes: BOTH,
      description:
        "Today in one read, as the app's Today page says it: the alerts (accounts short of what they hold back, unread bank texts, dates to confirm), this week's gym, eating and spending against its targets, the treat jar, the people nudge and the life line. Counts and fixed words; amounts in paise. Read-only.",
    },
    async () => client.get("/api/today"),
  );

  tool(
    ctx,
    "money_month_review",
    {
      scopes: MONEY,
      description:
        "One finished pay period in money in and out: income (actual and planned), spending against the allowance, Dates, what moved to savings against the plan, each goal's step, good weeks, the top categories and plain sentences, with the previous and next period's start. start is a pay period's first day (YYYY-MM-DD); left out, the last finished one. Amounts in paise. Read-only.",
      input: { start: day.optional() },
    },
    async ({ start }: { start?: string }) => client.get("/api/review/month", { start }),
  );

  tool(
    ctx,
    "dates_coming_up",
    {
      scopes: DATES,
      description:
        "Kept and planned dates from today to `days` ahead (default 14), soonest first: history_id, day, time when set, title and place. A surprise sealed for the person asking stays sealed (no title, only its hints). Read-only.",
      input: { days: z.number().int().min(1).max(60).optional() },
    },
    async ({ days }: { days?: number }) => {
      const n = days ?? 14;
      const kept = (await client.get("/api/dates/kept")) as { months?: { items?: KeptItem[] }[] };
      return { days: n, dates: upcomingKept(kept, todayInIndia(new Date()), n) };
    },
  );
}
