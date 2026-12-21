// Server-shaped pots for the Today tests: the owner's shape (₹5,397 of ₹12,000 for Myself, Dates ₹16,000,
// Kotak ₹6,839 short with a refill plan to March).
import type { AccountEarmarks, Plan, Pots } from "@/services/generated";

export const pots: Pots = {
  myself: { left_paise: 539_700, of_paise: 1_200_000, per_day_paise: 26_985, days_left: 20, held_back_paise: 0 },
  dates: { left_paise: 1_600_000, of_paise: 1_600_000, per_day_paise: 80_000, days_left: 20, held_back_paise: 0 },
  needs: { left_paise: 300_000, of_paise: 500_000, items: [], also_paid: [] },
  savings: {
    gap_paise: 683_900,
    dipped_paise: 683_900,
    back_with_move_paise: 0,
    short_paise: 683_900,
    no_refill_paise: 0,
    no_refill_goal: null,
    back_on_track_by: "2027-03-01",
    refill: [
      { month: "2027-01", paise: 800_000 },
      { month: "2027-02", paise: 800_000 },
    ],
    account_id: "kotak",
    gap_closed_by: null,
  },
  segments: {
    goals: { this_month_paise: 500_000, needs_monthly_paise: 800_000, count: 2 },
    reserve_balance_paise: 4_000_000,
    office_travel: { amount_paise: 200_000, paid_paise: 95_000, left_paise: 105_000 },
    donation: { amount_paise: 100_000, paid_paise: 15_000, left_paise: 85_000 },
    travel_paise: 30_000,
    date_travel_paise: 12_000,
  },
};

export const hdfc = {
  account_id: "hdfc",
  name: "HDFC",
  role: "spending",
  balance_paise: 3_000_000,
  balance_as_of: new Date(2026, 11, 10, 10, 4).toISOString(),
  balance_source: "bank_text",
  earmarks: [],
  promised_paise: 0,
  free: { paise: 0, how: { terms: [], result_paise: 0, result_label: "Free" } },
  gap: null,
  bank_check: null,
} as unknown as AccountEarmarks;

export const kotak = {
  ...hdfc,
  account_id: "kotak",
  name: "Kotak",
  role: "reserve",
  balance_as_of: null,
  balance_source: null,
  gap: { paise: 683_900, causes: [], text: "₹6,839 short" },
} as unknown as AccountEarmarks;

/** Just what Today reads of the plan. */
export const plan = {
  today: "2026-12-10",
  money_in: [],
  period: { start: "2026-11-30", until: "2026-12-30", days_left: 20, label: "December money", next_income: null },
  spending: { tracked: true, spent_paise: 123_400 },
  safe_to_spend: {
    paise: 539_700,
    how: {
      terms: [
        { label: "Personal left", paise: 639_700 },
        { label: "Kept for later", paise: -100_000 },
      ],
      result_paise: 539_700,
      result_label: "Safe to spend",
    },
  },
  per_week: { paise: 269_850, how: { terms: [], result_paise: 269_850, result_label: "Per week" } },
  status: "yellow",
  accounts: [hdfc, kotak],
  dates_pot: { budget_paise: 1_600_000, partner_paise: 0, your_budget_paise: 1_600_000, spent_paise: 0, planned_paise: 0, left_paise: 1_600_000 },
  pots,
  month_line: "Spending is on track; savings are ₹6,839 short, back on track by March.",
} as unknown as Plan;
