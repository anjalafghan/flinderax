import { describe, expect, test } from "bun:test";

import { monthAndYear, monthName } from "./format";

describe("month names", () => {
  test("a month and its year, always with the year", () => {
    expect(monthAndYear("2026-12")).toBe("December 2026");
    expect(monthAndYear("2027-01")).toBe("January 2027");
  });

  test("monthName adds the year only when it is not this year or next", () => {
    expect(monthName("2027-01-01", "2026-12-14")).toBe("January");
    expect(monthName("2029-03-01", "2026-12-14")).toBe("March 2029");
  });
});
