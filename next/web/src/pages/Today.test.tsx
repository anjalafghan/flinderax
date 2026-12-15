import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import { plan } from "@/money/pots/testData";
import { failWith, mockApi, renderPage } from "@/test/page";
import TodayPage from "./Today";

afterEach(cleanup);

describe("Today", () => {
  test("the order: hero, pots line, month line, freshness, savings dip, gaps", async () => {
    mockApi({ "/api/dashboard/summary": plan });
    renderPage(<TodayPage />);
    await screen.findByRole("heading", { name: "Left to spend until payday" });
    const text = document.body.textContent!;
    // The gap links come last: take the last place the sentence appears (the dip panel says it first).
    const at = (n: string) => (n === "Kotak is ₹6,839 short" ? text.lastIndexOf(n) : text.indexOf(n));
    const order = [
      "Left to spend until payday",
      "Needs ₹3,000 left",
      "Spending is on track",
      "HDFC from bank text",
      "taken from your goals",
      "Kotak is ₹6,839 short",
    ].map((t) => at(t));
    expect(order.every((i) => i >= 0)).toBe(true);
    expect([...order].sort((x, y) => x - y)).toEqual(order);
    expect(screen.queryByText(/Safe to spend/)).toBeNull();
    expect(screen.getByText(/until 30 Dec/)).toBeTruthy();
  });

  test("a gap shows in red with a link to its account on Money (PF6)", async () => {
    mockApi({ "/api/dashboard/summary": plan });
    renderPage(<TodayPage />);
    const links = await screen.findAllByRole("link", { name: "Kotak is ₹6,839 short" });
    const last = links[links.length - 1]!;
    expect(last.getAttribute("href")).toBe("/money#account-kotak");
    expect(last.className).toContain("text-accent-red");
  });

  test("a gap that all goes back with this month's move shows no gap link and no red", async () => {
    const savings = { ...plan.pots.savings, gap_paise: 145_000, dipped_paise: 0, back_with_move_paise: 145_000, short_paise: 0, back_on_track_by: null, refill: [] };
    const moved = { ...plan, month_line: "Spending is on track.", pots: { ...plan.pots, savings }, accounts: plan.accounts.map((a) => (a.account_id === "kotak" ? { ...a, gap: { paise: 145_000, causes: [], text: "₹1,450 short" } } : a)) };
    mockApi({ "/api/dashboard/summary": moved });
    renderPage(<TodayPage />);
    await screen.findByRole("heading", { name: "Left to spend until payday" });
    expect(screen.queryByText(/short/)).toBeNull();
    expect(screen.getAllByText("₹1,450 goes back to savings with this month's move").length).toBeGreaterThan(0);
  });

  test("a failed load says so", async () => {
    mockApi({ "/api/dashboard/summary": failWith(500, { message: "Not now" }) });
    renderPage(<TodayPage />);
    expect(await screen.findByRole("alert")).toBeTruthy();
  });
});
