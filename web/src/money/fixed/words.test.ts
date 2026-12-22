import { describe, expect, test } from "bun:test";

import type { CommitmentOut } from "@/services/generated";
import { byDay, errorField, monthsLeft, ordinal, paidByLine, scheduleLine, tagsOf } from "./words";

const base: CommitmentOut = {
  commitment_id: "c1",
  label: "Office travel",
  amount_paise: 200000,
  day_of_month: 5,
  account_id: "hdfc",
  category: "office_travel",
  bucket: "needs",
  frequency: "monthly",
  due_month: null,
  every_months: 1,
  first_month: null,
  waiting_from: null,
  to_account_id: null,
  active: true,
  start_month: null,
  end_month: null,
  spread: false,
  card_id: null,
  paused_until: null, emi: false,
};

describe("fixed payment words", () => {
  test("ordinal days", () => {
    expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 31].map(ordinal)).toEqual(["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "31st"]);
  });

  test("the schedule line for each cadence", () => {
    expect(scheduleLine(base)).toBe("₹2,000 a month · 5th");
    expect(scheduleLine({ ...base, every_months: 4, first_month: "2026-12" })).toBe("₹2,000 each time · 5th");
    expect(scheduleLine({ ...base, frequency: "yearly", due_month: 3 })).toBe("₹2,000 a year · 5 March");
    expect(scheduleLine({ ...base, frequency: "yearly", due_month: null })).toBe("₹2,000 a year · 5th, month not set");
  });

  test("tags: paid in bits, every few months, put off, paused", () => {
    expect(tagsOf(base)).toEqual([]);
    expect(tagsOf({ ...base, spread: true })).toEqual(["Paid in bits"]);
    expect(tagsOf({ ...base, every_months: 4, first_month: "2027-01", waiting_from: "2026-12" })).toEqual(["Every 4 months", "Put off to January 2027"]);
    expect(tagsOf({ ...base, active: false })).toEqual(["Paused"]);
  });

  test("by day, then by name", () => {
    const rows = [
      { ...base, commitment_id: "b", label: "Rent", day_of_month: 5 },
      { ...base, commitment_id: "a", label: "Phone", day_of_month: 9 },
      { ...base, commitment_id: "c", label: "Gym", day_of_month: 5 },
    ];
    expect(byDay(rows).map((c) => c.label)).toEqual(["Gym", "Rent", "Phone"]);
  });

  test("a server refusal keeps the field it names and is worded plainly", () => {
    expect(errorField("day_of_month must be between 1 and 31", "day")).toEqual({ field: "day", message: "The day must be between 1 and 31" });
    expect(errorField("label is required", "label")).toEqual({ field: "label", message: "Give it a name" });
    expect(errorField("The amount: must be more than zero", "amount")).toEqual({ field: "amount", message: "The amount: must be more than zero" });
    expect(errorField("Say which month it is first due (first_month, like 2026-12)", "first")).toEqual({ field: "first", message: "Say which month it is first due" });
    expect(errorField("Only a monthly payment can be paid through the month", "spread").field).toBe("spread");
    // No field, or one this form doesn't have: shown under the form, never guessed from the words.
    expect(errorField("day_of_month must be between 1 and 31").field).toBeNull();
    expect(errorField("That account isn't one of yours", "nope").field).toBeNull();
  });

  test("who pays it, and how many are left", () => {
    const names = { accounts: [{ account_id: "hdfc", name: "HDFC" }], cards: [{ card_id: "main", card_name: "Main Card" }] };
    const emi = { ...base, label: "AC EMI", card_id: "main", account_id: "kotak", end_month: "2027-01" };
    expect(monthsLeft("2027-01", "2026-12-16")).toBe(2);
    expect(monthsLeft("2027-01", "2027-01-20")).toBe(1);
    expect(monthsLeft("2026-11", "2026-12-16")).toBe(0);
    expect(paidByLine(emi, names, "2027-01-02")).toBe("Paid by Main Card · 1 left");
    expect(paidByLine(emi, names, "2026-12-16")).toBe("Paid by Main Card · 2 left");
    expect(paidByLine({ ...emi, end_month: "2026-11" }, names, "2026-12-16")).toBe("Paid by Main Card · Ended");
    expect(paidByLine(base, names, "2026-12-16")).toBe("Paid from HDFC");
    expect(paidByLine({ ...base, account_id: null }, names, "2026-12-16")).toBeNull();
  });

  test("a pause shows until its month", () => {
    expect(tagsOf({ ...base, paused_until: "2027-01" }, "2026-12-16")).toContain("Paused until January 2027");
    expect(tagsOf({ ...base, paused_until: "2026-11" }, "2026-12-16")).not.toContain("Paused until November 2026");
  });
});
