import { expect, test } from "bun:test";

import { isDone } from "./diary";
import type { KeptView } from "./types";

const date = (over: Partial<KeptView>) => ({ sealed: false, day: "2026-12-20", rating: null, ...over }) as KeptView;

test("a date folds into the diary once it is rated, or two weeks on; never before it happens or while it is sealed", () => {
  const today = "2026-12-22";
  expect(isDone(date({}), today)).toBe(false);
  expect(isDone(date({ rating: 4 }), today)).toBe(true);
  expect(isDone(date({ day: "2026-12-01" }), today)).toBe(true);
  expect(isDone(date({ day: today, rating: 5 }), today)).toBe(false);
  expect(isDone(date({ day: "2026-12-29" }), today)).toBe(false);
  expect(isDone(date({ day: "2026-12-01", sealed: true }), today)).toBe(false);
});
