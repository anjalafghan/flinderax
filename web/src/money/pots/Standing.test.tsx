import { afterEach, expect, test } from "bun:test";
import { cleanup, screen, within } from "@testing-library/react";

import type { Plan } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
import TodayPage from "@/pages/Today";
import { Standing } from "./Standing";
import { plan } from "./testData";

afterEach(cleanup);

const standing: Plan["standing"] = {
  have_paise: 15_821_062,
  parts: [
    { kind: "spend", paise: 0 },
    { kind: "bills", paise: 3_360_514 },
    { kind: "dates", paise: 577_960 },
    { kind: "savings", paise: 2_413_674 },
    { kind: "moving", paise: 12_714 },
    { kind: "locked", paise: 9_456_200 },
  ],
  short_paise: 2_342_728,
  short_text: "₹23,427.28 promised to savings backup isn't in the bank yet. Cards and bills are covered.",
};

test("the total, each part once with where it lives, and what is promised beyond it", () => {
  mockApi({});
  renderPage(<Standing plan={{ ...plan, standing }} />);
  const card = screen.getByRole("region", { name: "Where your money is" });
  expect(card.textContent).toContain("₹1,58,210.62");
  const parts = within(within(card).getByRole("list", { name: "What it is kept for" })).getAllByRole("link");
  expect(parts.map((l) => l.textContent)).toEqual([
    "Yours to spend₹0",
    "Cards and bills21%₹33,605.14",
    "Dates and trips4%₹5,779.60",
    "Savings and goals15%₹24,136.74",
    "On its way between accounts<1%₹127.14",
    "Locked deposits60%₹94,562",
    // The shortage on its own row, in red, with the way to fix it; its sentence is what a screen reader hears.
    "Promised, not there yet−₹23,427.28Fix ",
  ]);
  expect(within(card).getByRole("link", { name: /isn't in the bank yet/ }).getAttribute("href")).toBe("/money/goals");
});

test("Today says a shortage once: in the card, not again as an alert", async () => {
  mockApi({
    "/api/dashboard/summary": { ...plan, standing },
    "/api/today": {
      alerts: [
        { kind: "gap", count: 1, text: "Kotak is ₹23,427.28 short: tap to see why", to: "/money/accounts#account-kotak" },
        { kind: "question", count: 1, text: "1 withdrawal from Kotak to explain", to: "/money#questions" },
      ],
      week: { gym_days: 0, gym_target: 3, healthy_days: 0, healthy_target: 5, within_means: true, money_tracked: true, met: 0, run: 0, ticked: false },
      treat_jar_paise: null,
      people_nudge: null,
      life_line: "A fresh week.",
    },
  });
  renderPage(<TodayPage />);
  await screen.findByText("A fresh week.");
  // Questions are asked by "To review", not listed as links.
  expect(screen.queryByText("1 withdrawal from Kotak to explain")).toBeNull();
  expect(screen.queryByText(/tap to see why/)).toBeNull();
  expect(screen.getAllByRole("link", { name: /isn't in the bank yet/ })).toHaveLength(1);
  expect(screen.getByRole("button", { name: "Can I afford…?" })).toBeTruthy();
});

test("a plan saved offline before the card existed shows none", () => {
  mockApi({});
  renderPage(<Standing plan={{ ...plan, standing: undefined } as unknown as Plan} />);
  expect(screen.queryByText("Where your money is")).toBeNull();
});
