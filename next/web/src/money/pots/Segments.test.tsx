import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import type { Plan } from "@/services/generated";
import { Segments } from "./Segments";
import { plan } from "./testData";

afterEach(cleanup);

const withSegments = (over: Partial<Plan["pots"]["segments"]>) =>
  ({ ...plan, pots: { ...plan.pots, segments: { ...plan.pots.segments, ...over } } } as Plan);
const show = (p: Plan) =>
  render(
    <MemoryRouter>
      <Segments plan={p} />
    </MemoryRouter>
  );

describe("Segments", () => {
  test("every box says its figure and its line", () => {
    show(plan);
    expect(screen.getByRole("button", { name: "Goals: ₹5,000, this month · 2 goals" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Savings: ₹40,000, ₹6,839 short" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Office travel: ₹1,050, to pay · ₹950 of ₹2,000 paid" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Donation: ₹850, to pay · ₹150 of ₹1,000 paid" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Travel: ₹300, spent this period" })).toBeTruthy();
    expect(screen.getByRole("progressbar", { name: "Office travel paid" }).getAttribute("aria-valuenow")).toBe("95000");
    expect(screen.getByRole("progressbar", { name: "Donation paid" }).getAttribute("aria-valuemax")).toBe("100000");
  });

  test("a box with nothing behind it is not drawn", () => {
    show(withSegments({ goals: null, reserve_balance_paise: null, office_travel: null, donation: null, travel_paise: 0 }));
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });

  test("savings with no shortfall says it is in the reserve", () => {
    show({ ...withSegments({}), pots: { ...plan.pots, segments: plan.pots.segments, savings: { ...plan.pots.savings, short_paise: 0 } } } as Plan);
    expect(screen.getByRole("button", { name: "Savings: ₹40,000, in the reserve" })).toBeTruthy();
  });

  test("a goal with no date does not say it needs ₹0 a month", () => {
    show(withSegments({ goals: { this_month_paise: 2_400_000, needs_monthly_paise: 0, count: 1 } }));
    fireEvent.click(screen.getByRole("button", { name: /^Goals/ }));
    expect(screen.getByText("₹24,000 goes towards your goals this month.")).toBeTruthy();
  });

  test("tapping a box opens its sheet", () => {
    show(plan);
    fireEvent.click(screen.getByRole("button", { name: /^Office travel/ }));
    expect(screen.getByRole("dialog", { name: "Office travel" })).toBeTruthy();
    expect(screen.getByText(/₹950 of ₹2,000 paid\. ₹1,050 is still held/)).toBeTruthy();
  });
});
