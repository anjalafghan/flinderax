import { describe, expect, test } from "bun:test";

import type { SavingsOut } from "@/services/generated";
import { hdfc, pots } from "./testData";
import { alsoPaidText, freshness, goesBackText, needsItemsText, takenText, offlineFrom, perDay, potLine, refillText, refreshed, relative, savingsText } from "./words";

const now = new Date(2026, 11, 10, 12, 0, 0);
const ago = (mins: number) => now.getTime() - mins * 60_000;

describe("pot words", () => {
  test("the owner's figures", () => {
    expect(potLine(pots.myself)).toBe("₹5,397 of ₹12,000 left");
    expect(perDay(pots.myself)).toBe("₹269.85/day · 20 days left");
    expect(freshness(hdfc, now)).toBe("HDFC from bank text, 10:04 today");
    expect(refreshed(ago(2), now)).toBe("Refreshed 2 min ago");
    expect(refillText(pots.savings)).toBe("back on track by March");
  });

  test("nothing left, one day left", () => {
    expect(potLine({ ...pots.myself, left_paise: 0, of_paise: 539_700 })).toBe("₹0 of ₹5,397 left");
    expect(perDay({ ...pots.myself, days_left: 1 })).toBe("₹269.85/day · 1 day left");
  });

  test("relative times", () => {
    expect(relative(ago(0), now)).toBe("just now");
    expect(relative(ago(5), now)).toBe("5 min ago");
    expect(relative(ago(120), now)).toBe("2 h ago");
    expect(relative(new Date(2026, 11, 9, 18, 40).getTime(), now)).toBe("yesterday 18:40");
    expect(relative(new Date(2026, 11, 5, 9, 0).getTime(), now)).toBe("5 Dec");
  });

  test("freshness: sources, yesterday, older, no time", () => {
    const at = (d: Date) => ({ ...hdfc, balance_as_of: d.toISOString() });
    expect(freshness({ ...at(new Date(2026, 11, 9, 18, 40)), balance_source: "statement" }, now)).toBe("HDFC from statement, yesterday 18:40");
    expect(freshness({ ...at(new Date(2026, 11, 2, 8, 0)), balance_source: "typed" }, now)).toBe("HDFC from typed in, 2 Dec");
    expect(freshness({ ...hdfc, balance_as_of: null, balance_source: "typed" }, now)).toBe("HDFC from typed in");
  });

  test("estimate_says_texts_since", () => {
    const stmt = { ...hdfc, balance_source: "statement", balance_as_of: "2026-12-05T10:00:00Z" };
    const later = new Date(2026, 11, 15, 9, 0);
    expect(freshness(stmt, later, 3)).toBe("HDFC estimated: statement 5 Dec + 3 texts since");
  });

  test("one_text_is_singular", () => {
    const stmt = { ...hdfc, balance_source: "statement", balance_as_of: "2026-12-05T10:00:00Z" };
    expect(freshness(stmt, new Date(2026, 11, 15, 9, 0), 1)).toBe("HDFC estimated: statement 5 Dec + 1 text since");
  });

  test("carried_over_is_an_estimate", () => {
    const carried = { ...hdfc, balance_source: "weird", balance_as_of: "2026-12-05T10:00:00Z" };
    expect(freshness(carried, new Date(2026, 11, 15, 9, 0))).toBe("HDFC estimated: carried over, 5 Dec");
    expect(freshness({ ...carried, balance_as_of: null }, now)).toBe("HDFC estimated: carried over");
    expect(freshness({ ...hdfc, balance_source: null }, now)).toContain("estimated: carried over");
  });

  test("an_instant_after_local_midnight_is_today", () => {
    // 18:45 UTC is 00:15 the next day in India; the page shows the viewer's own day.
    const was = process.env.TZ;
    process.env.TZ = "Asia/Kolkata";
    try {
      const nine = new Date("2026-12-15T09:00:00+05:30");
      const a = { ...hdfc, balance_as_of: "2026-12-14T18:45:00Z" };
      expect(freshness(a, nine)).toBe("HDFC from bank text, 00:15 today");
      expect(relative(Date.parse("2026-12-14T18:45:00Z"), nine)).toBe("8 h ago");
    } finally {
      if (was === undefined) delete process.env.TZ;
      else process.env.TZ = was;
    }
  });

  test("offline_from_words", () => {
    expect(offlineFrom(new Date(2026, 11, 10, 9, 12).getTime(), now)).toBe("Offline, from 09:12");
    expect(offlineFrom(new Date(2026, 11, 9, 18, 40).getTime(), now)).toBe("Offline, from yesterday 18:40");
    expect(offlineFrom(new Date(2026, 11, 5, 9, 0).getTime(), now)).toBe("Offline, from 5 Dec");
  });

  test("savings: a dip, an unpaced dip, nothing", () => {
    expect(savingsText(pots.savings)).toBe("Savings ₹6,839 short, back on track by March");
    const unpaced: SavingsOut = { ...pots.savings, back_on_track_by: null, refill: [], no_refill_paise: 683_900, no_refill_goal: "Backup" };
    expect(savingsText(unpaced)).toBe("Savings ₹6,839 short, no refill set yet");
    expect(savingsText({ ...unpaced, gap_paise: 683_900, dipped_paise: 683_900, back_with_move_paise: 100_000, short_paise: 1_267_800 })).toBe("Savings ₹12,678 short, no refill set yet");
    expect(savingsText({ ...unpaced, gap_paise: 0, dipped_paise: 0, short_paise: 0, no_refill_paise: 0 })).toBe("Savings on track");
  });

  test("no percentage anywhere", () => {
    const all = [potLine(pots.myself), perDay(pots.myself), freshness(hdfc, now), refreshed(ago(2), now), refillText(pots.savings), savingsText(pots.savings)].join(" ");
    expect(all).not.toMatch(/%/);
  });
});

describe("kept money words", () => {
  const dipped: SavingsOut = { ...pots.savings, gap_paise: 0, dipped_paise: 3_291_000, short_paise: 3_291_000, back_on_track_by: "2027-02-01", refill: [{ month: "2026-12", paise: 2_122_600 }, { month: "2027-01", paise: 1_168_400 }] };
  const goals = [{ name: "iPhone", drawn_paise: 526_300 }, { name: "Backup", drawn_paise: 2_125_100 }, { name: "Emergency", drawn_paise: 639_600 }, { name: "Trip", drawn_paise: 0 }];

  test("says what took the money and when it is back", () => {
    expect(takenText(dipped, goals)).toBe("₹32,910 taken from 3 goals · back by Feb");
    expect(takenText({ ...dipped, gap_paise: 200_000, short_paise: 3_491_000 }, goals)).toBe("₹32,910 taken from 3 goals · back by Feb · ₹2,000 spent from savings");
    expect(takenText({ ...dipped, dipped_paise: 0, gap_paise: 200_000, short_paise: 200_000 }, [])).toBe("₹2,000 spent from savings");
    expect(takenText({ ...dipped, back_on_track_by: null, refill: [], no_refill_paise: 3_291_000 }, goals.slice(0, 1))).toBe("₹32,910 taken from 1 goal · no refill set yet");
    expect(takenText({ ...dipped, short_paise: 0 }, goals)).toBe("");
  });

  test("goes back, by month", () => {
    expect(goesBackText(dipped)).toBe("Dec ₹21,226 · Jan ₹11,684, whole by February");
    expect(goesBackText({ ...dipped, back_on_track_by: null, refill: [], no_refill_paise: 5 })).toBe("no refill set yet");
  });

  test("needs list and the ones left out", () => {
    const item = (label: string) => ({ label, left_paise: 0, amount_paise: 1 });
    expect(needsItemsText([item("Office travel"), item("Donation")])).toBe("Office travel, Donation");
    expect(alsoPaidText([])).toBe("");
    expect(alsoPaidText([{ label: "SIP", kind: "invest", amount_paise: 2_500_000, paid: true }, { label: "RD for trips", kind: "dates", amount_paise: 200_000, paid: true }])).toBe(
      "Not counted here: SIP ₹25,000 (invest) · RD for trips ₹2,000 (for dates)",
    );
  });
});
