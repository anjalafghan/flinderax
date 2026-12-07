import { describe, expect, test } from "bun:test";

import type { Commitment } from "@/services/types";
import {
  byDay,
  cadenceOf,
  dueMonthMissing,
  matches,
  monthlyShare,
  overview,
  runsIn,
} from "./fixed";

const base: Commitment = {
  commitment_id: "c",
  label: "SIP",
  amount_paise: 2_500_000,
  day_of_month: 10,
  account_id: "hdfc",
  category: "sip",
  bucket: "savings",
  frequency: "monthly",
  due_month: null,
  every_months: 1,
  first_month: null,
  to_account_id: null,
  active: true,
  start_month: null,
  end_month: null,
  spread: false,
};
const c = (over: Partial<Commitment>): Commitment => ({ ...base, ...over });

const yearly = c({
  commitment_id: "y",
  label: "Gym",
  amount_paise: 700_000,
  day_of_month: 1,
  frequency: "yearly",
  bucket: "needs",
  account_id: "kotak",
});
const perfume = c({
  commitment_id: "p",
  label: "Perfume",
  amount_paise: 400_000,
  day_of_month: 15,
  every_months: 4,
  first_month: "2027-05",
  bucket: "needs",
  account_id: "kotak",
});

describe("fixed payments", () => {
  test("a monthly share is all, a twelfth, or one round of saving", () => {
    expect(monthlyShare(base)).toBe(2_500_000);
    expect(monthlyShare(yearly)).toBe(58_333);
    expect(monthlyShare(perfume)).toBe(100_000);
  });

  test("set-asides are yearly or every few months; a yearly one without a month is flagged", () => {
    expect(cadenceOf(base)).toBe("monthly");
    expect(cadenceOf(yearly)).toBe("set-aside");
    expect(cadenceOf(perfume)).toBe("set-aside");
    expect(dueMonthMissing(yearly)).toBe(true);
    expect(dueMonthMissing(c({ frequency: "yearly", due_month: 6 }))).toBe(false);
  });

  test("filters by cadence or bucket", () => {
    expect(matches(base, "all")).toBe(true);
    expect(matches(base, "monthly")).toBe(true);
    expect(matches(base, "set-aside")).toBe(false);
    expect(matches(yearly, "needs")).toBe(true);
    expect(matches(yearly, "savings")).toBe(false);
  });

  test("the overview leaves paused payments out and groups by account", () => {
    const o = overview(
      [base, yearly, perfume, c({ commitment_id: "x", active: false })],
      "2026-12",
    );
    expect(o.active).toBe(3);
    expect(o.total_paise).toBe(2_500_000 + 58_333 + 100_000);
    expect(o.byBucket).toEqual({ savings: 2_500_000, needs: 158_333, wants: 0 });
    expect(o.byAccount).toEqual([
      { account_id: "hdfc", count: 1, total_paise: 2_500_000 },
      { account_id: "kotak", count: 2, total_paise: 158_333 },
    ]);
  });

  test("a payment counts only from its start month to its last month, as the planner counts it", () => {
    const ended = c({ commitment_id: "e", end_month: "2026-11" });
    const later = c({ commitment_id: "l", start_month: "2027-01" });
    const lastMonth = c({ commitment_id: "m", start_month: "2026-12", end_month: "2026-12" });
    expect(runsIn(ended, "2026-12")).toBe(false);
    expect(runsIn(later, "2026-12")).toBe(false);
    expect(runsIn(later, "2027-01")).toBe(true);
    expect(runsIn(lastMonth, "2026-12")).toBe(true);
    expect(runsIn(c({ active: false }), "2026-12")).toBe(false);
    const o = overview([base, ended, later, lastMonth], "2026-12");
    expect(o.active).toBe(2);
    expect(o.total_paise).toBe(2 * 2_500_000);
  });

  test("sorts by due day, then name", () => {
    expect(byDay([perfume, base, yearly]).map((x) => x.label)).toEqual([
      "Gym",
      "SIP",
      "Perfume",
    ]);
  });
});
