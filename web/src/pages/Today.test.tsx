import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen, fireEvent } from "@testing-library/react";

import { plan } from "@/money/pots/testData";
import type { TodayOut } from "@/services/generated";
import { failWith, mockApi, renderPage } from "@/test/page";
import TodayPage from "./Today";

afterEach(cleanup);

const today: TodayOut = {
  alerts: [
    { kind: "gap", count: 1, text: "Kotak is ₹6,839 short: tap to see why", to: "/money/accounts#account-kotak" },
    { kind: "question", count: 1, text: "1 withdrawal from Kotak to explain", to: "/money#questions" },
  ],
  week: { gym_days: 2, gym_target: 3, healthy_days: 4, healthy_target: 5, within_means: true, money_tracked: true, met: 2, run: 0, ticked: true },
  treat_jar_paise: null,
  people_nudge: "Friend A is due a call",
  life_line: "2 of 3 this week.",
};
const answers = { "/api/dashboard/summary": plan, "/api/today": today };

describe("Today", () => {
  test("the daily view leads with spending room and leaves planning closed until requested", async () => {
    const api = mockApi(answers);
    renderPage(<TodayPage />);
    await screen.findByText("2 of 3 this week.");
    expect(screen.getByRole("heading", { name: "Safe to spend" })).toBeTruthy();
    expect(screen.getByText(/until 30 Dec/)).toBeTruthy();
    expect(screen.getByText(/HDFC from bank text/)).toBeTruthy();
    expect(screen.queryByText("Review plan")).toBeNull();
    expect(screen.queryByLabelText("Your spending update")).toBeNull();
    expect(screen.queryByText("Spending pots")).toBeNull();
    expect(api.requested).not.toContain("/api/money/planning");
    const toggle = screen.getByRole("button", {name: /Pots and payments/});
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(toggle);
    expect(screen.getByText("Spending pots")).toBeTruthy();
    expect(screen.getByText("Kept money")).toBeTruthy();
    expect(screen.getByText(/since 30 Nov/)).toBeTruthy();
    expect(document.body.textContent).toContain("taken from your goals");
    expect(screen.getByRole("link", {name: /Financial review/})).toBeTruthy();
  });

  test("a gap alert links to its account, the nudge to People", async () => {
    mockApi(answers);
    renderPage(<TodayPage />);
    const gap = await screen.findByRole("link", { name: "Kotak is ₹6,839 short: tap to see why" });
    expect(gap.getAttribute("href")).toBe("/money/accounts#account-kotak");
    expect(screen.getByRole("link", { name: "Friend A is due a call" }).getAttribute("href")).toBe("/people");
  });

  test("an empty TodayOut: the ticks and the line, no alerts, no treat jar, no nudge", async () => {
    mockApi({ ...answers, "/api/today": { alerts: [], week: { ...today.week, gym_days: 0, healthy_days: 0, met: 0, ticked: false }, treat_jar_paise: null, people_nudge: null, life_line: "A fresh week." } });
    renderPage(<TodayPage />);
    await screen.findByText("A fresh week.");
    expect(screen.getByText("Gym 0 of 3")).toBeTruthy();
    expect(screen.queryByText(/Treat jar/)).toBeNull();
    expect(screen.queryByText(/to explain/)).toBeNull();
  });

  test("a gap that all goes back with this month's move has no alert (the server leaves it out)", async () => {
    const savings = { ...plan.pots.savings, gap_paise: 145_000, dipped_paise: 0, back_with_move_paise: 145_000, short_paise: 0, back_on_track_by: null, refill: [] };
    const moved = { ...plan, month_line: "Spending is on track.", pots: { ...plan.pots, savings }, accounts: plan.accounts.map((a) => (a.account_id === "kotak" ? { ...a, gap: { paise: 145_000, causes: [], text: "₹1,450 short" } } : a)) };
    mockApi({ ...answers, "/api/dashboard/summary": moved, "/api/today": { ...today, alerts: [] } });
    renderPage(<TodayPage />);
    await screen.findByRole("heading", { name: "Safe to spend" });
    expect(screen.queryByText(/short/)).toBeNull();
    fireEvent.click(screen.getByRole("button", {name: /Pots and payments/}));
    expect(screen.getAllByText("₹1,450 goes back to savings with this month's move").length).toBeGreaterThan(0);
  });

  test("a failed load says so", async () => {
    mockApi({ "/api/dashboard/summary": failWith(500, { message: "Not now" }) });
    renderPage(<TodayPage />);
    expect(await screen.findByRole("alert")).toBeTruthy();
  });
});
