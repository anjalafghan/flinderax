import { describe, expect, test } from "bun:test";

import type { SavingsOut } from "@/services/generated";
import { hdfc, pots } from "./testData";
import { freshness, perDay, potLine, refillText, refreshed, relative, savingsText } from "./words";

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
    expect(freshness({ ...hdfc, balance_as_of: null, balance_source: "weird" }, now)).toBe("HDFC from estimate");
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
