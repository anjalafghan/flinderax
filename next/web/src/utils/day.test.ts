import { describe, expect, test } from "bun:test";

import { localDay, todayIst } from "./day";

describe("day", () => {
  test("localDay pads the month and the day", () => {
    expect(localDay(new Date(2026, 0, 5))).toBe("2026-01-05");
    expect(localDay(new Date(2026, 11, 31, 23, 59))).toBe("2026-12-31");
  });

  test("todayIst is a YYYY-MM-DD day", () => {
    expect(todayIst()).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });
});
