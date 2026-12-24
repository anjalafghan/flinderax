// The connector's plain read tools: each is one GET against next's API, passed through as is. The
// server enforces the privacy rules (sealed surprises answer 404, quiet marks and one partner's
// answers are never returned), so nothing here filters. Money is integer paise in the API.
// `scopes` is what the token needs (the same as `http/tokens/scopes.rs::required_scopes` gives the path).
import { z } from "zod";
import { DATES, MONEY } from "./register.ts";

export interface ToolDef {
  name: string;
  scopes: readonly string[];
  description: string;
  path: (args: any) => string;
  query?: (args: any) => Record<string, string | number | undefined>;
  input?: z.ZodRawShape;
  /** What of the answer the connector passes on (all of it when left out). */
  shape?: (data: any) => unknown;
}

/** Each row without the keys the page's "What was it?" buttons use (`picker`, `guess`, `start`):
 * ready writes for the app, many per row, and no use to the connector (answering is the app's). */
const withoutPicker = (data: unknown) =>
  Array.isArray(data) ? data.map((row) => (row && typeof row === "object" ? Object.fromEntries(Object.entries(row).filter(([k]) => !["picker", "guess", "start"].includes(k))) : row)) : data;

type Pot = { label?: unknown; options?: { label?: unknown }[] };

/** Questions as [`withoutPicker`], each with its choices in words: every pot of its picker and
 * what that pot names, without the writes. */
const questionsShape = (data: unknown) => {
  const kept = withoutPicker(data);
  if (!Array.isArray(data) || !Array.isArray(kept)) return kept;
  return kept.map((row, i) => {
    const picker = (data[i] as { picker?: unknown } | null)?.picker;
    if (!row || typeof row !== "object" || !Array.isArray(picker)) return row;
    const choices = (picker as Pot[]).map((p) => {
      const names = (p.options ?? []).map((o) => String(o.label));
      return names.length > 0 ? { pot: String(p.label), names } : { pot: String(p.label) };
    });
    return { ...row, choices };
  });
};

const year = z.number().int().min(2000).max(2100);
const month = z.number().int().min(1).max(12);

export const tools: ToolDef[] = [
  {
    name: "preview_draw",
    scopes: DATES,
    description: "Preview one date-jar slip that fits a specified evening without recording a draw, peek, or kept date. Give the evening date and optional budget in integer paise and maximum duration.",
    input: {
      when: z.string().regex(/^\d{4}-\d{2}-\d{2}$/),
      budget_paise: z.number().int().min(0).optional(),
      max_duration: z.enum(["short", "half_day", "full_day", "weekend"]).optional(),
    },
    path: () => "/api/dates/preview-draw",
    query: (a) => ({ when: a.when, budget_paise: a.budget_paise, max_duration: a.max_duration }),
  },
  {
    name: "pending_did_it_happen",
    scopes: DATES,
    description: "Kept dates whose day has passed and nobody has confirmed or cancelled them. Sealed titles remain hidden for the partner.",
    path: () => "/api/dates/pending-happened",
  },
  // Money. Amounts are integer paise (100 paise = 1 rupee).
  {
    name: "money_planning",
    scopes: MONEY,
    description: "Household review, emergency and lifestyle runway in tenths of months, insurance, tax, balance sheet, retirement and stress tests. Profile amounts are rupee strings. Review monetary amounts are integer paise. Projections use editable assumptions.",
    path: () => "/api/money/planning",
  },
  {
    name: "money_calendar_targets",
    scopes: MONEY,
    description: "Twelve future calendar budgets based on expected income, monthly shares of bills, goals and card EMIs. Signed remainder in paise. Projections only. Never use as cash available today.",
    path: () => "/api/money/calendar",
  },
  {
    name: "money_groceries",
    scopes: MONEY,
    description: "Grocery advances, outstanding household claims and repayments in paise. Repayments restore personal money once. Never count them as salary.",
    path: () => "/api/money/groceries",
  },
  {
    name: "money_rollover",
    scopes: MONEY,
    description: "Last month's tracked personal leftover, cash backing and reviewed split. An offer is not a bank movement.",
    path: () => "/api/money/rollover",
  },
  {
    name: "money_dates_funding",
    scopes: MONEY,
    description: "Shared allowance remaining and whether this month's expected contribution is waiting, fronted or confirmed. Integer paise. No outing details. A confirmation does not post a credit.",
    path: () => "/api/money/funding",
  },
  {
    name: "money_summary",
    scopes: MONEY,
    description: "The whole money plan for today: Safe to Spend (and per week), this pay period's budget and spending, each account and what it holds back, card money, open questions, the Dates pot, what to do next and in what order, upcoming payments, spare money and wants. funding: each account's allocated, funded and awaiting money in the order it is paid, each goal's funded money and projected fully-funded month, and how a savings gap closes (the same figures as money_goals). Amounts in paise.",
    path: () => "/api/dashboard/summary",
  },
  {
    name: "money_accounts",
    scopes: MONEY,
    description: "Bank accounts, cash and deposits with their balances in paise and account_id (for money_set_balance).",
    path: () => "/api/accounts",
  },
  {
    name: "money_cards",
    scopes: MONEY,
    description: "Credit cards: card_id, name, bank, last 4 digits, and the latest outstanding the person recorded, less the payments made since, with its change since the one before; total_due_paise is that outstanding across every card. What the plan holds back for each card is in money_summary. Amounts in paise.",
    path: () => "/api/card/get_all_cards",
  },
  {
    name: "money_transactions",
    scopes: MONEY,
    description:
      "Every transaction of one month (bank texts, statement lines, typed ones), newest first: payee, amount in paise, category, account or card, source (sms, email, paste, manual), whether a hand correction locked the category, and note: the person's own UPI note (DATE FOOD, CAB TO METRO) from the bank statement. The note says what the money was for; trust it over the payee name when tagging. month defaults to this month.",
    input: { month: z.string().regex(/^\d{4}-\d{2}$/).optional() },
    path: () => "/api/ingest/transactions",
    query: (a) => ({ month: a.month }),
    shape: withoutPicker,
  },
  {
    name: "money_bills_upcoming",
    scopes: MONEY,
    description: "Fixed payments, card bills and planned dates due in the next 30 days, soonest first, each with what is already covered. Amounts in paise.",
    path: () => "/api/bills",
  },
  {
    name: "money_goals",
    scopes: MONEY,
    description:
      "Savings goals (needs and wants) and their progress. saved_paise is what a goal is allocated; funding says what of it is really backed by cash: allocated, funded (paid in order: card money, then bills, then the emergency fund, then planned spending and envelopes, then other safety money), awaiting (allocated less funded) and available (funded money usable without a named withdrawal; none for a protected goal), and forecast: when it is projected fully funded (funded_by, from a month-by-month walk of the plan) against its deadline, with outlook done, on_time, late, open or unknown. Behind this month is not the same as late. accounts: each account holding goals, its balance and what of its promises is backed. recovery: for an account holding less than it promises, when the savings goals don't take close it (from_savings_by), the transfer that would close it now, the goals whose allocation could be lowered instead, and each way's effect on goal dates. Say awaiting money as not there: never call it spendable. Joy never moves money by itself. Amounts in paise.",
    path: () => "/api/goals",
  },
  {
    name: "money_wants",
    scopes: MONEY,
    description: "The Wants section: the wants allowance this pay period and each want envelope (what it holds, what it asks a month, paused or not). Amounts in paise.",
    path: () => "/api/wants",
  },
  {
    name: "money_questions",
    scopes: MONEY,
    description: "Money that left the reserve and still needs saying what it was for (\"₹2,380 left the reserve on 8 Dec. What was it?\"), plus those answered in the last 45 days with their answers (said: the answer in words, part by part), what is still due of each (due_paise) and its choices in words (each pot, and the want envelopes, need goals or bills it names). Answering is done in the app. Amounts in paise.",
    path: () => "/api/money/questions",
    shape: questionsShape,
  },
  {
    name: "money_transfers_in",
    scopes: MONEY,
    description:
      "Credits into the reserve account over the last `days` (default 60), newest first, and what each was for: savings (the monthly top-up) or card (money set aside for card spends and bills), mixed (joy's split: savings first until this period's top-up is met, the rest card money), or none (not counted as a transfer of the person's own money). tapped means an \"I moved\" tap is matched to it; confirmed means the person already said what it was for. Use it to cross-check joy's split against the person's habit. Amounts in paise.",
    input: { days: z.number().int().min(1).max(400).optional() },
    path: () => "/api/moves/transfers",
    query: (a) => ({ days: a.days }),
  },
  {
    name: "money_surplus",
    scopes: MONEY,
    description:
      "Spare money in the reserve: what it holds beyond card money, set-asides, its floor and goal money, and the plan for it (first the next yearly bill it pays within 90 days, then goals that are behind, by priority; the rest stays as savings). Applying it is done in the app. Amounts in paise.",
    path: () => "/api/plan/surplus",
  },

  // Dates (the Date Jar). Surprises sealed for the signed-in person are never returned.
  {
    name: "dates_jar",
    scopes: DATES,
    description: "The date jar: the current draw state.",
    path: () => "/api/dates/jar",
  },
  {
    name: "dates_slips",
    scopes: DATES,
    description: "The slips in the jar (ideas for dates).",
    path: () => "/api/dates/slips",
  },
  {
    name: "dates_packs",
    scopes: DATES,
    description: "Available slip packs.",
    path: () => "/api/dates/packs",
  },
  {
    name: "dates_kept",
    scopes: DATES,
    description: "Kept and planned dates, and past ones with outcomes (history_id for dates_link_transactions).",
    path: () => "/api/dates/kept",
  },
  {
    name: "dates_regulars",
    scopes: DATES,
    description: "Regular outings and how often they happen.",
    path: () => "/api/dates/regulars",
  },
  {
    name: "dates_year",
    scopes: DATES,
    description: "Dates for a year (defaults to the current year).",
    input: { year: year.optional() },
    path: (a) => (a.year ? `/api/dates/year/${a.year}` : "/api/dates/year"),
  },
  {
    name: "dates_month",
    scopes: DATES,
    description: "Dates for one month.",
    input: { year, month },
    path: (a) => `/api/dates/year/${a.year}/${a.month}`,
  },
  {
    name: "dates_summary",
    scopes: DATES,
    description: "Couple summary: partner link and shared state.",
    path: () => "/api/joy/summary",
  },
  {
    name: "dates_settle",
    scopes: DATES,
    description: "Who paid for what between the two of you, and the balance.",
    path: () => "/api/joy/settle",
  },
];
