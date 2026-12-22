import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, within } from "@testing-library/react";

import type { Plan } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Headline } from "./Headline";
import { inHandText } from "./words";
import { fixedLine } from "./words";

afterEach(cleanup);

/** What the owner saw on a copy of their data (15 Dec): ₹4,522 in HDFC, all of it held. */
const plan = {
  today: "2026-12-15",
  status: "red",
  period: { start: "2026-11-30", until: "2026-12-30", days_left: 15, label: "December money", next_income: null },
  safe_to_spend: {
    paise: 0,
    how: {
      terms: [
        { label: "HDFC balance", paise: 452_200 },
        { label: "Fixed payments before 30 Dec", paise: -158_800 },
        { label: "Kept for Dates", paise: -293_400 },
      ],
      result_paise: 0,
      result_label: "Safe to spend",
    },
  },
  per_week: { paise: 0, how: { terms: [], result_paise: 0, result_label: "Per week" } },
  pots: { myself: { per_day_paise: 0 } },
  in_hand: {
    in_hand_paise: 452_200,
    free_paise: 0,
    short_paise: 0,
    held: [
      { kind: "dates", label: "", paise: 293_400, ref_id: null },
      { kind: "fixed", label: "office travel", paise: 158_800, ref_id: "office" },
    ],
  },
  fixed: [
    { commitment_id: "office", label: "office travel", spread: true, amount_paise: 200_000, paid_paise: 41_200, left_paise: 158_800, day_passed: false },
    { commitment_id: "sip", label: "SIP", spread: false, amount_paise: 2_500_000, paid_paise: 2_500_000, left_paise: 0, day_passed: true },
  ],
  fixed_left_paise: 158_800,
  dates_pot: { budget_paise: 1_600_000, partner_paise: 800_000, your_budget_paise: 800_000, spent_paise: 1_306_600, planned_paise: 0, left_paise: 293_400 },
} as unknown as Plan;

describe("Headline (O-1, O-2)", () => {
  test("free to spend, then the money in hand and what each part is held for", () => {
    renderPage(<Headline plan={plan} />);
    expect(screen.getByRole("heading", { name: "Safe to spend" })).toBeTruthy();
    const want = "₹0 free to spend · ₹4,522 in hand: ₹2,934 for Dates, ₹1,588 for office travel";
    expect(inHandText(plan)).toBe(want);
    fireEvent.click(screen.getByText("₹4,522 in hand"));
    // Each held part is tappable.
    expect(screen.getByRole("button", { name: "₹2,934 for Dates" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "₹1,588 for office travel" })).toBeTruthy();
    // Today's own card: the days left, and the working behind "How it adds up".
    expect(screen.getByRole("img", { name: "15 of 30 days left" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Can I afford…?" })).toBeTruthy();
  });

  test("a fixed payment opens every fixed payment: amount, paid so far, left", () => {
    renderPage(<Headline plan={plan} />);
    fireEvent.click(screen.getByText("₹4,522 in hand"));
    fireEvent.click(screen.getByRole("button", { name: "₹1,588 for office travel" }));
    const sheet = screen.getByRole("dialog", { name: "Fixed payments before 30 Dec" });
    const items = within(sheet).getAllByRole("listitem");
    expect(items.map((i) => i.textContent)).toEqual([
      "office travel₹2,000 · paid ₹412 · left ₹1,588Paid in bits through the month by what you file under it.",
      "SIP₹25,000 · its day has passed · left ₹0",
    ]);
    expect(items[0]!.getAttribute("aria-current")).toBe("true");
    expect(within(sheet).getByText(/Held for them until payday/).textContent).toBe("Held for them until payday: ₹1,588");
    // The whole sum is still there, inside.
    expect(within(sheet).getByText("₹4,522 HDFC balance − ₹1,588 Fixed payments before 30 Dec − ₹2,934 Kept for Dates = ₹0 Safe to spend")).toBeTruthy();
    fireEvent.click(within(sheet).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  test("Dates opens what is left of the Dates budget", () => {
    renderPage(<Headline plan={plan} />);
    fireEvent.click(screen.getByText("₹4,522 in hand"));
    fireEvent.click(screen.getByRole("button", { name: "₹2,934 for Dates" }));
    const sheet = screen.getByRole("dialog", { name: "₹2,934 for Dates" });
    expect(within(sheet).getByRole("list", { name: "Dates this month" }).textContent).toBe("Dates budget₹16,000Spent on dates₹13,066Left₹2,934");
    expect(within(sheet).getByRole("link", { name: "Open Dates" }).getAttribute("href")).toBe("/joy");
  });

  test("short: what is held is more than what is in hand", () => {
    const short = { ...plan, in_hand: { in_hand_paise: 100_000, free_paise: 0, short_paise: 58_800, held: [{ kind: "fixed", label: "office travel", paise: 158_800, ref_id: "office" }] } } as Plan;
    expect(inHandText(short)).toBe("₹0 free to spend · ₹1,000 in hand: ₹1,588 for office travel; ₹588 short");
  });

  test("a fixed payment's line", () => {
    expect(fixedLine(plan.fixed[0]!)).toBe("₹2,000 · paid ₹412 · left ₹1,588");
    expect(fixedLine({ ...plan.fixed[1]!, day_passed: false, paid_paise: 0, left_paise: 2_500_000 })).toBe("₹25,000 · paid ₹0 · left ₹25,000");
  });
});
