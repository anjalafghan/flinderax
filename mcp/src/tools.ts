// The connector's plain read tools: each is one GET against an existing joy endpoint, passed through
// as is. The server enforces the privacy rules (sealed surprises answer 404, quiet marks and one
// partner's answers are never returned), so nothing here filters. Money is integer paise in the API.
// `scopes` is what the token needs (the same as `required_scopes` in src/app.rs gives the path).
import { z } from "zod";
import { BOTH, DATES, MONEY } from "./register.ts";

export interface ToolDef {
  name: string;
  scopes: readonly string[];
  description: string;
  path: (args: any) => string;
  query?: (args: any) => Record<string, string | number | undefined>;
  input?: z.ZodRawShape;
}

const year = z.number().int().min(2000).max(2100);
const month = z.number().int().min(1).max(12);

export const tools: ToolDef[] = [
  {
    name: "get_brief",
    scopes: BOTH,
    description: "One compact daily summary: bills and commitments due in seven days, safe-to-spend this month, reward fund score, wedding and emergency fund pace, unread bank-text count, and the next kept date (sealed titles stay hidden). Money is integer paise.",
    path: () => "/api/brief",
  },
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
  // Money (Flinderax). Amounts are integer paise (100 paise = 1 rupee).
  {
    name: "money_summary",
    scopes: MONEY,
    description: "Dashboard summary: where the month stands. Amounts in paise.",
    path: () => "/api/dashboard/summary",
  },
  {
    name: "money_insights",
    scopes: MONEY,
    description: "Spending insights and observations from the dashboard.",
    path: () => "/api/dashboard/insights",
  },
  {
    name: "money_analytics",
    scopes: MONEY,
    description: "Spending analytics by category and period.",
    path: () => "/api/dashboard/analytics",
  },
  {
    name: "money_forecast",
    scopes: MONEY,
    description: "Forward-looking cash forecast from the plan.",
    path: () => "/api/plan/forecast",
  },
  {
    name: "money_commitments",
    scopes: MONEY,
    description: "Recurring commitments (rent, subscriptions, loans).",
    path: () => "/api/plan/commitment/list",
  },
  {
    name: "money_income",
    scopes: MONEY,
    description: "Income sources in the plan.",
    path: () => "/api/plan/income/list",
  },
  {
    name: "money_bills_upcoming",
    scopes: MONEY,
    description: "Upcoming bills.",
    path: () => "/api/bills",
  },
  {
    name: "money_year_outflows",
    scopes: MONEY,
    description: "The year view of large planned outflows.",
    path: () => "/api/year",
  },
  {
    name: "money_goals",
    scopes: MONEY,
    description: "Savings goals and progress.",
    path: () => "/api/goals",
  },
  {
    name: "money_accounts",
    scopes: MONEY,
    description:
      "Bank accounts, cash and deposits with their balances in paise and account_id (for money_add_transaction).",
    path: () => "/api/account/list",
  },
  {
    name: "money_cards",
    scopes: MONEY,
    description: "All cards with balances, limits and card_id (for money_add_transaction).",
    path: () => "/api/card/get_all_cards",
  },
  {
    name: "money_transactions",
    scopes: MONEY,
    description:
      "Every transaction of one month (bank texts, statement lines, typed ones), newest first: payee, amount in paise, category, account or card, source (sms, statement, paste, manual), whether a hand correction locked the category, and note: the person's own UPI remark (CAB RIDE TO METRO, CAR CLEANING) when the statement carried one. The note says what the money was for; trust it over the payee name when tagging. month defaults to this month.",
    input: { month: z.string().regex(/^\d{4}-\d{2}$/).optional() },
    path: () => "/api/ingest/transactions",
    query: (a) => ({ month: a.month }),
  },
  {
    name: "money_uncategorized_payees",
    scopes: MONEY,
    description:
      "Payees with untagged spending, biggest first: how many rows, how much, the last date, a suggested category when joy has one, and a sample narration (long reference numbers masked). Locked rows are left out. Defaults: last 365 days, 40 payees.",
    input: {
      days: z.number().int().min(1).max(3650).optional(),
      limit: z.number().int().min(1).max(200).optional(),
    },
    path: () => "/api/ingest/payees",
    query: (a) => ({ status: "uncategorized", days: a.days, limit: a.limit }),
  },
  {
    name: "money_month_review",
    scopes: MONEY,
    description: "Month review.",
    path: () => "/api/review/month",
  },
  {
    name: "money_checkin",
    scopes: MONEY,
    description: "Status of the money check-in.",
    path: () => "/api/checkin",
  },
  {
    name: "money_reconcile",
    scopes: MONEY,
    description:
      "What did joy miss? For each bank account, compares the change between two observed balances (bank alerts with Avl Bal, statement balances, typed balances) with the transactions, auto-posts and moves joy recorded. status is gap, reconciled or never (fewer than two observed balances). Each gap gives its window, the signed gap (negative = money went out that joy did not see), the expected range, unattributed rows with no account as a hint, and the newest alert date (a long silence usually means the phone forwarder stopped). Amounts in paise.",
    path: () => "/api/ingest/reconcile",
  },
  {
    name: "money_transfers_in",
    scopes: MONEY,
    description:
      "Credits into the reserve account (Kotak) over the last `days` (default 60), newest first, and what each was for: savings (the monthly top-up) or card (money set aside for card spends and bills), mixed (joy's split: savings first until this period's top-up is met, the rest card money), or none (not counted as a transfer of the person's own money). tapped means an \"I moved\" tap is matched to it; confirmed means the person already said what it was for. Use it to cross-check joy's split against the person's habit: one big savings transfer early in the month, then small card top-ups. Amounts in paise.",
    input: { days: z.number().int().min(1).max(400).optional() },
    path: () => "/api/moves/transfers",
    query: (a) => ({ days: a.days }),
  },
  {
    name: "money_surplus",
    scopes: MONEY,
    description:
      "Money the plan does not need: cash in the spending account beyond what this pay period still needs, and suggestions for it in order (pay back savings skipped this month, top up a short reserve, the next big yearly bill, a goal or a trip, a reward up to ₹2,000), plus a bigger RD or SIP after three months in a row under the allowance. Suggestions only: nothing moves until the person does it. Amounts in paise.",
    path: () => "/api/plan/surplus",
  },
  {
    name: "rewards_fund",
    scopes: MONEY,
    description:
      "The reward fund: this month's score across money (40%), health, relationships and future (20% each) with each area's points against its learned target and a tip for the weakest one; what past months paid (up to ₹2,000 a month, never more than was saved under the spending allowance); and the wallet balance. Use it to coach which small step would raise this month's payout. Amounts in paise.",
    path: () => "/api/rewards/fund",
  },
  {
    name: "rewards_list",
    scopes: MONEY,
    description:
      "Treats on the wishlist and what unlocks each (a goal share, a streak, or simply enough in the wallet), with their state and claim history. Amounts in paise.",
    path: () => "/api/rewards",
  },

  {
    name: "money_export_all",
    scopes: BOTH,
    description:
      "Everything you own as one JSON file: every table of money and people data, plus your couple's Dates data (sealed surprises and your partner's marks excluded). Large: for analysis prefer query (SQL over this same data). Amounts are paise.",
    path: () => "/api/export",
  },
  {
    name: "analyses_list",
    scopes: MONEY,
    description:
      "Analyses already saved in the app, newest first. Read these before writing a new one so you build on them instead of repeating them.",
    path: () => "/api/analyses",
  },

  // Dates (Joy). Surprises sealed for the signed-in person are never returned.
  {
    name: "dates_coming_up",
    scopes: DATES,
    description: "What is coming up: planned dates, bills and occasions.",
    path: () => "/api/coming-up",
  },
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
    description: "Kept and planned dates, and past ones with outcomes.",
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
