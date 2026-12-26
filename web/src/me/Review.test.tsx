import { cleanup, screen } from "@testing-library/react";
import { afterEach, describe, expect, test } from "bun:test";

import type { MonthReview } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
import Review from "./Review";

afterEach(cleanup);

const review: MonthReview = {
  start: "2026-10-30",
  end: "2026-11-29",
  income_paise: 9_100_000,
  planned_income_paise: 9_500_000,
  spent_paise: 400_000,
  allowance_paise: 539_700,
  dates_spent_paise: 90_000,
  dates_allowance_paise: 150_000,
  moved_to_savings_paise: 300_000,
  planned_move_paise: 300_000,
  goals: [{ name: "Emergency", added_paise: 500_000, saved_paise: 2_500_000, target_paise: 3_000_000 }],
  good_weeks: 3,
  weeks: 4,
  top: [
    { category: "Food", paise: 150_000 },
    { category: "Shopping", paise: 50_000 },
  ],
  sentences: ["You spent ₹4,000 of your ₹5,397: ₹1,397 to spare.", "₹3,000 went to savings, all of the plan.", "3 good weeks of 4."],
  before: { income_paise: 9_100_000, spent_paise: 520_000, dates_spent_paise: null, moved_to_savings_paise: 200_000 },
  previous: "2026-09-30",
  next: null,
};

describe("Review", () => {
  test("the sentences render verbatim and the figures are the server's", async () => {
    mockApi({ "/api/review/month": review });
    renderPage(<Review />);
    for (const line of review.sentences) expect(await screen.findByText(line)).toBeTruthy();
    expect(screen.getByText("₹91,000")).toBeTruthy(); // what came in
    expect(screen.getByText("₹95,000")).toBeTruthy(); // planned
    expect(screen.getByText("₹5,397")).toBeTruthy(); // allowance
    // Each big figure against the period before.
    expect(screen.getByText("the same as the period before")).toBeTruthy();
    expect(screen.getByText("₹1,200 less than the period before")).toBeTruthy();
    expect(screen.getByText("₹1,000 more than the period before")).toBeTruthy();
    expect(screen.getByText("Food")).toBeTruthy();
    expect(screen.getByText("Emergency")).toBeTruthy();
  });

  test("Next is absent on the latest finished period; Previous goes to the one before", async () => {
    mockApi({ "/api/review/month": review });
    renderPage(<Review />);
    await screen.findByText(review.sentences[0]!);
    expect(screen.queryByRole("link", { name: /Next/ })).toBeNull();
    expect(screen.getByRole("link", { name: /Previous/ }).getAttribute("href")).toBe("/me/review?start=2026-09-30");
  });

  test("Next shows when the server names a later period", async () => {
    mockApi({ "/api/review/month": { ...review, before: null, previous: null, next: "2026-11-30" } });
    renderPage(<Review />);
    await screen.findByText(review.sentences[0]!);
    expect(screen.getByRole("link", { name: /Next/ }).getAttribute("href")).toBe("/me/review?start=2026-11-30");
    expect(screen.queryByRole("link", { name: /Previous/ })).toBeNull();
  });
});
