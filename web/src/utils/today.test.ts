import { describe, expect, test } from "bun:test";

import type { DashboardSummary, UpcomingItem } from "@/services/types";
import { greeting, weekAhead } from "./today";

describe("greeting", () => {
  test("follows the time of day", () => {
    expect(greeting(new Date(2026, 11, 5, 8), false)).toBe("Good morning.");
    expect(greeting(new Date(2026, 11, 5, 13), false)).toBe("Good afternoon.");
    expect(greeting(new Date(2026, 11, 5, 21), false)).toBe("Good evening.");
  });
  test("speaks to both partners in a couple", () => {
    expect(greeting(new Date(2026, 11, 5, 8), true)).toBe("Good morning, both of you.");
  });
});

describe("weekAhead", () => {
  const item = (date: string, kind: UpcomingItem["kind"]): UpcomingItem => ({
    date,
    label: "x",
    amount_paise: 0,
    kind,
  });
  test("counts dates and bills in the next seven days only", () => {
    const summary = {
      upcoming: [
        item("2026-12-07", "planned_date"),
        item("2026-12-08", "card_due"),
        item("2026-12-09", "commitment"),
        item("2026-12-12", "planned_date"),
        item("2026-12-20", "planned_date"),
      ],
    } as DashboardSummary;
    expect(weekAhead(summary, new Date(2026, 11, 5))).toEqual({ dates: 2, bills: 2 });
  });
});
