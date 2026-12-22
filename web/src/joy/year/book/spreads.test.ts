import { describe, expect, test } from "bun:test";

import type { YearDate, YearPhoto } from "../api";
import { MOST_ON_PAGE, halves, monthOf, monthsOf, stand } from "./spreads";

const date = (title: string, day: string, month: number): YearDate => ({ title, slip_key: title.toLowerCase(), visit: 1, place: "", kind: "local", kind_label: "", tags: [], day, rating: 0, href: `/joy/year/2026/${month}` });
const photo = (id: number, title: string, when: string): YearPhoto => ({ id, date_id: id, url: `/p/${id}`, title, when });

describe("the year book's months", () => {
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
    expect(got[1]!.pops.map((p) => p.photos.map((x) => x.id))).toEqual([[], [1, 3]]);
  });

  test("every pop-up stands on the page, near rows in front, none on the same spot", () => {
    for (let n = 0; n <= MOST_ON_PAGE; n++) {
      const spots = stand(n);
      expect(spots.length).toBe(n);
      expect(new Set(spots.map((s) => `${s.x},${s.y}`)).size).toBe(n);
      for (const [i, s] of spots.entries()) {
        expect(s.x).toBeGreaterThanOrEqual(18);
        expect(s.x).toBeLessThanOrEqual(82);
        expect(s.y).toBeLessThanOrEqual(92);
        if (i) expect(s.y).toBeGreaterThanOrEqual(spots[i - 1]!.y);
      }
    }
  });

  test("an odd month puts the extra date on the left page", () => {
    expect(halves([1, 2, 3])).toEqual([[1, 2], [3]]);
    expect(halves([])).toEqual([[], []]);
  });
});
