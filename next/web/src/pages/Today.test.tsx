import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import type { Plan } from "@/services/generated";
import { failWith, mockApi, renderPage } from "@/test/page";
import TodayPage from "./Today";

afterEach(cleanup);

/** Just what Today reads of the plan. */
const plan = {
  today: "2026-12-10",
  period: { start: "2026-11-30", until: "2026-12-30", days_left: 20, label: "December money", next_income: null },
  safe_to_spend: {
    paise: 539_700,
    how: {
      terms: [
        { label: "Personal left", paise: 639_700 },
        { label: "Kept for later", paise: -100_000 },
      ],
      result_paise: 539_700,
      result_label: "Safe to spend",
    },
  },
  accounts: [
    {
      account_id: "kotak",
      name: "Kotak",
      role: "reserve",
      balance_paise: 1_942_400,
      balance_as_of: null,
      earmarks: [],
      free: { paise: -787_900, how: { terms: [], result_paise: -787_900, result_label: "Free" } },
      gap: { paise: 787_900, causes: [], text: "₹7,879 short" },
      bank_check: null,
    },
  ],
} as unknown as Plan;

describe("Today", () => {
  test("one card: what is left to spend, its how line, until payday", async () => {
    mockApi({ "/api/dashboard/summary": plan });
    renderPage(<TodayPage />);
    expect(await screen.findByRole("heading", { name: "Left to spend this period" })).toBeTruthy();
    expect(screen.getByText("₹5,397")).toBeTruthy();
    expect(screen.getByText("₹6,397 Personal left − ₹1,000 Kept for later = ₹5,397 Safe to spend")).toBeTruthy();
    expect(screen.getByText(/until 30 Dec/)).toBeTruthy();
  });

  test("a gap shows in red with a link to its account on Money (PF6)", async () => {
    mockApi({ "/api/dashboard/summary": plan });
    renderPage(<TodayPage />);
    const link = await screen.findByRole("link", { name: "Kotak is ₹7,879 short" });
    expect(link.getAttribute("href")).toBe("/money#account-kotak");
    expect(link.className).toContain("text-accent-red");
  });

  test("a failed load says so", async () => {
    mockApi({ "/api/dashboard/summary": failWith(500, { message: "Not now" }) });
    renderPage(<TodayPage />);
    expect(await screen.findByRole("alert")).toBeTruthy();
  });
});
