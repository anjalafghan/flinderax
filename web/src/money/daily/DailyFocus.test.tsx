import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { current, dismiss } from "@/components/ui/toast";
import { Toaster } from "@/components/ui/toaster";
import type { DailyCheck, Plan, ReserveOffer } from "@/services/generated";
import { renderPage } from "@/test/page";
import { plan as base } from "../pots/testData";
import { fakeFetch } from "../wants/testData";
import TodayPage from "@/pages/Today";
import { DailyFocus } from "./DailyFocus";

const original = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = original;
  for (const t of current()) dismiss(t.id);
});

const offer: ReserveOffer = {
  period: "2026-11-30",
  key: "everyday:2026-12-25",
  card: "Everyday",
  reserve: "Kotak",
  account_id: "kotak",
  open_paise: 200000,
  gap_paise: 150000,
  max_paise: 150000,
};
const daily: DailyCheck = {
  personal_over_paise: 150000,
  dates_over_paise: 0,
  cards_paise: 200000,
  ready_paise: 50000,
  card_gap_paise: 150000,
  other_gap_paise: 0,
  offer,
};
function show(change: Partial<DailyCheck> = {}, extra: Partial<Plan> = {}) {
  const plan = { ...base, actions: [], daily: { ...daily, ...change }, ...extra };
  const f = fakeFetch({}, () => ({ move_id: "cover-1", status: true }));
  globalThis.fetch = f.fetch;
  renderPage(
    <>
      <DailyFocus plan={plan} />
      <Toaster />
    </>
  );
  return f.posts;
}

test("one gap, a review before any write, then undo", async () => {
  const posts = show();
  expect(screen.getByText("You’re ₹1,500 over your personal budget")).toBeTruthy();
  expect(screen.getByLabelText("Your spending update").textContent).toContain("HDFC can cover ₹500 of ₹2,000");
  expect(screen.queryByText(/₹3,000/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Review ₹1,500 from Kotak" }));
  expect(posts).toHaveLength(0);
  fireEvent.click(screen.getByRole("button", { name: "Set aside ₹1,500" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]?.url).toBe("/api/money/cover");
  expect(posts[0]?.body).toEqual({ offer, amount: null });
  expect(posts[0]?.key).toBeTruthy();
  fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
  await waitFor(() => expect(posts[1]?.body).toEqual({ move_id: "cover-1" }));
  expect(posts[1]?.url).toBe("/api/moves/undo");
});

test("a smaller amount is sent as typed", async () => {
  const posts = show();
  fireEvent.click(screen.getByText("Review ₹1,500 from Kotak"));
  fireEvent.click(screen.getByText("Use a smaller amount"));
  fireEvent.change(screen.getByLabelText("Amount in rupees"), { target: { value: "275.25" } });
  fireEvent.click(screen.getByText("Set aside this amount"));
  await waitFor(() => expect(posts[0]?.body).toEqual({ offer, amount: "275.25" }));
});

test("a shortage alone doesn't imply overspending or offer protected savings", () => {
  show({ personal_over_paise: 0, offer: null });
  expect(screen.getByText("₹1,500 short for cards")).toBeTruthy();
  expect(screen.queryByText(/over your personal budget/)).toBeNull();
  expect(screen.queryByText(/from Kotak/)).toBeNull();
  expect(screen.getByRole("link", { name: "Review balances" })).toBeTruthy();
});

test("when cash covers the bill, overspending alone doesn't ask for more cash", () => {
  show({ card_gap_paise: 0, ready_paise: 200000, offer: null });
  expect(screen.getByText(/enough cash.*resets on 30 Dec/)).toBeTruthy();
  expect(screen.queryByText(/still needed/)).toBeNull();
});

test("only Dates went over, personal spending stays separate", () => {
  show({ personal_over_paise: 0, dates_over_paise: 22000, card_gap_paise: 0, cards_paise: 0, ready_paise: 0, offer: null });
  expect(screen.getByText("Dates is ₹220 over budget")).toBeTruthy();
  expect(screen.getByRole("link", { name: "Review Dates" }).getAttribute("href")).toBe("/joy/kept");
  expect(screen.queryByText(/personal budget/)).toBeNull();
});

test("Today refreshes after confirmation and a covered bill doesn't restore spending money", async () => {
  const plan = {
    ...base,
    actions: [],
    daily,
    safe_to_spend: { ...base.safe_to_spend, paise: 0 },
    per_week: { ...base.per_week, paise: 0 },
    pots: { ...base.pots, myself: { ...base.pots.myself, left_paise: 0, per_day_paise: 0 } },
  };
  const summary = { "/api/dashboard/summary": plan, "/api/accounts": [] };
  const f = fakeFetch(summary, () => {
    plan.daily = { ...daily, card_gap_paise: 0, cards_paise: 50000, offer: null };
    return { move_id: "m", status: true };
  });
  globalThis.fetch = f.fetch;
  renderPage(<TodayPage />);
  fireEvent.click(await screen.findByText("Review ₹1,500 from Kotak"));
  fireEvent.click(screen.getByText("Set aside ₹1,500"));
  await screen.findByText(/enough cash to cover the card/);
  expect(screen.queryByText(/Review ₹1,500 from Kotak/)).toBeNull();
  expect(screen.getByText("₹0", {selector: "p"})).toBeTruthy();
  expect(screen.queryByText(/\/ day/)).toBeNull();
  expect(screen.getByText("You’re ₹1,500 over your personal budget")).toBeTruthy();
});
