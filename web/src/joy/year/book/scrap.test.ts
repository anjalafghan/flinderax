import { describe, expect, test } from "bun:test";

import type { YearDate, YearPhoto } from "../api";
import { LAYOUT, monthOf, monthsOf, pagesOf, seedOf, torn } from "./scrap";

const date = (title: string, day: string, month: number): YearDate => ({ title, slip_key: title.toLowerCase(), visit: 1, place: "", kind: "local", kind_label: "", tags: [], day, rating: 0, href: `/joy/year/2026/${month}` });
const photo = (id: number, title: string, when: string): YearPhoto => ({ id, date_id: id, url: `/p/${id}`, title, when });

describe("the year's scrapbook", () => {
  test("a month's number comes from its page's address", () => {
    expect(monthOf("/joy/year/2026/11")).toBe(11);
    expect(monthOf("/joy/year/2026")).toBe(0);
    expect(monthOf("/joy/year/2026/13")).toBe(0);
  });

  test("only months with dates, in order; the same place twice keeps each visit's own photos", () => {
    const got = monthsOf(
      [date("Café", "10 Nov", 11), date("Café", "12 Nov", 11), date("Walk", "18 Oct", 10)],
      [photo(1, "Café", "12 Nov"), photo(2, "Walk", "18 Oct"), photo(3, "Café", "12 Nov")],
    );
    expect(got.map((m) => m.month)).toEqual([10, 11]);
    expect(got[1]!.dates.map((p) => p.photos.map((x) => x.id))).toEqual([[], [1, 3]]);
  });

  test("a month's pages hold every date once, in order: one beside the name, then two a page", () => {
    expect(pagesOf([])).toEqual([]);
    expect(pagesOf([1])).toEqual([[1]]);
    expect(pagesOf([1, 2, 3, 4, 5, 6])).toEqual([[1], [2, 3], [4, 5], [6]]);
  });

  test("a date is torn and stuck the same way every time, and two dates differ", () => {
    const a = seedOf("cat café 9 Nov");
    expect(torn(a)).toBe(torn(a));
    expect(torn(a)).not.toBe(torn(seedOf("blue tokai 10 Nov")));
    for (const n of torn(a, 6).match(/-?\d+\.\d/g)!.map(Number)) {
      expect(n).toBeGreaterThanOrEqual(0);
      expect(n).toBeLessThanOrEqual(100);
    }
  });

  test("nothing is stuck past the edge of the page, straight or mirrored", () => {
    for (const layout of Object.values(LAYOUT))
      for (const [x, y, w] of Object.values(layout)) {
        expect(Math.abs(x) + w / 2).toBeLessThanOrEqual(50);
        expect(y).toBeGreaterThan(5);
        expect(y).toBeLessThan(95);
      }
  });
});
