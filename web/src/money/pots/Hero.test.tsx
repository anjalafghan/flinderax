import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import type { Plan } from "@/services/generated";
import { Hero } from "./Hero";
import { plan, pots } from "./testData";

afterEach(cleanup);

const show = (p: Plan) =>
  render(
    <MemoryRouter>
      <Hero plan={p} />
    </MemoryRouter>
  );
const withPots = (over: Partial<Plan["pots"]>) => ({ ...plan, pots: { ...plan.pots, ...over } } as Plan);

describe("Hero", () => {
  test("Myself and Dates are rings that say what is left of the whole and go to Money", () => {
    show(plan);
    expect(screen.getByRole("heading", { name: "Spending pots" })).toBeTruthy();
    const myself = screen.getByRole("link", { name: "Myself: ₹5,397 left of ₹12,000. Open Money" });
    expect(myself.getAttribute("href")).toBe("/money");
    expect(screen.getByRole("link", { name: "Dates: ₹16,000 left of ₹16,000. Open Money" }).getAttribute("href")).toBe("/money");
    // The ring shows the figure and nothing else: no "left", no "spent", no percentage.
    expect(myself.textContent).toBe("Myself₹5,397");
    expect(myself.querySelector("circle:nth-of-type(2)")?.getAttribute("stroke-dasharray")).toBeTruthy();
    expect(myself.textContent).not.toMatch(/left|spent|used|%/);
  });

  test("a pot that is spent past its budget is drawn red with an empty arc", () => {
    const p = {
      ...plan,
      spending: { ...plan.spending, overspend_paise: 512454, personal_left_paise: 0, dates: { allowance_paise: 1600000, spent_paise: 1603000, left_paise: -3000 } },
    } as Plan;
    show(p);
    const dates = screen.getByRole("link", { name: "Dates: ₹0 left of ₹16,000, over budget. Open Money" });
    expect(dates.querySelector(".stroke-accent-red")).toBeNull();
    expect(dates.textContent).toBe("Dates₹0");
    expect(dates.querySelector(".text-accent-red")).toBeTruthy();
  });

  test("an older saved plan with no segments still draws", () => {
    const old = { ...plan, pots: { ...plan.pots, segments: undefined } } as unknown as Plan;
    show(old);
    expect(screen.getByRole("link", { name: /^Myself/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Office travel/ })).toBeNull();
  });

  test("hero renders without Dates", () => {
    show(withPots({ dates: null }));
    expect(screen.getByRole("link", { name: /^Myself/ })).toBeTruthy();
    expect(screen.queryByRole("link", { name: /^Dates/ })).toBeNull();
  });

  test("office travel and donation stay bars that fill as they are paid", () => {
    show(plan);
    expect(screen.getByRole("button", { name: "Office travel: ₹1,050, to pay · ₹950 of ₹2,000 paid" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Donation: ₹850, to pay · ₹150 of ₹1,000 paid" })).toBeTruthy();
    expect(screen.getByRole("progressbar", { name: "Office travel paid" }).getAttribute("aria-valuenow")).toBe("95000");
    expect(screen.getByRole("progressbar", { name: "Donation paid" }).getAttribute("aria-valuemax")).toBe("100000");
    expect(screen.getByText(/Travel ₹300 spent this period/)).toBeTruthy();
  });

  test("tapping Office travel opens its sheet", () => {
    show(plan);
    fireEvent.click(screen.getByRole("button", { name: /^Office travel/ }));
    expect(screen.getByRole("dialog", { name: "Office travel" })).toBeTruthy();
    expect(screen.getByText(/₹950 of ₹2,000 paid\. ₹1,050 is still held/)).toBeTruthy();
  });

  test("Myself over budget still offers the way to cover it", () => {
    show({ ...plan, spending: { ...plan.spending, overspend_paise: 512454, personal_left_paise: 0 } } as Plan);
    expect(screen.getByRole("link", { name: /Myself is ₹5,124.54 over/ }).getAttribute("href")).toBe("/me#cover");
  });
});

test("held money isn't spending, and a planned date needs only the shortfall", () => {
  const p = withPots({ dates: { ...pots.dates!, left_paise: 177517, held_back_paise: 217657 } });
  show({
    ...p,
    spending: {
      ...p.spending,
      personal_left_paise: 0,
      overspend_paise: 512454,
      dates: { allowance_paise: 1600000, spent_paise: 1204826, left_paise: 395174 },
    },
  });
  expect(screen.getByRole("link", { name: "Dates: ₹3,951.74 left of ₹16,000. Open Money" })).toBeTruthy();
  const cost = screen.getByLabelText("Outing · ₹");
  fireEvent.change(cost, { target: { value: "2700" } });
  fireEvent.change(screen.getByLabelText("Travel · ₹"), { target: { value: "500" } });
  expect(screen.getByText(/₹1,424.83 more needed/)).toBeTruthy();
  expect(screen.getByText(/₹751.74 would remain/)).toBeTruthy();
  fireEvent.change(cost, { target: { value: "3500" } });
  expect(screen.getByText(/₹48.26 over the shared budget/)).toBeTruthy();
  fireEvent.change(cost, { target: { value: "1.001" } });
  expect(screen.getByText(/two decimal places/)).toBeTruthy();
});

test("the combined suggestion shows the offset once and clears for a smaller outing", () => {
  const p = withPots({ dates: { ...pots.dates!, left_paise: 177517, held_back_paise: 217657 } });
  show({
    ...p,
    date_transfer: { reserve: "Kotak", spending: "HDFC", gap_paise: 217657, short_paise: 0, keep_for_cards_paise: 16800, net_paise: 200857 },
    spending: { ...p.spending, dates: { allowance_paise: 1600000, spent_paise: 1204826, left_paise: 395174 } },
  });
  expect(screen.getByText("₹2,008.57")).toBeTruthy();
  expect(screen.getByText("Kotak → HDFC")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Outing · ₹"), { target: { value: "2350" } });
  expect(screen.queryByText("₹2,008.57")).toBeNull();
  expect(screen.getByText(/₹574.83 more needed/)).toBeTruthy();
});
