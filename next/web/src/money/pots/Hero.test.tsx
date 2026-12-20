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
  test("headings, and a progress bar per pot showing used amounts against budgets", () => {
    show(plan);
    expect(screen.getByRole("heading", { name: "Left to spend until payday" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Myself" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Dates" })).toBeTruthy();
    const bars = screen.getAllByRole("progressbar", { name: /used$/ });
    expect(bars.map((b) => [b.getAttribute("aria-valuenow"), b.getAttribute("aria-valuemax")])).toEqual([
      [String(pots.myself.of_paise - pots.myself.left_paise), String(pots.myself.of_paise)],
      [String(pots.dates!.of_paise - pots.dates!.left_paise), String(pots.dates!.of_paise)],
    ]);
    expect(screen.getByText("₹6,603 of ₹12,000 used · 55%")).toBeTruthy();
    expect(screen.getByText("₹269.85/day · 20 days left")).toBeTruthy();
  });

  test("a held-back note shows only when held_back_paise is above 0", () => {
    const { unmount } = show(plan);
    expect(screen.queryByText(/funding gap/)).toBeNull();
    unmount();
    show(withPots({ myself: { ...pots.myself, held_back_paise: 1_561_000 } }));
    expect(screen.getByText("₹15,610 funding gap")).toBeTruthy();
  });

  test("date travel shows inside Dates only when there is some", () => {
    const { unmount } = show(plan);
    expect(screen.getByText("₹120 on date travel")).toBeTruthy();
    unmount();
    show(withPots({ segments: { ...pots.segments, date_travel_paise: 0 } }));
    expect(screen.queryByText(/date travel/)).toBeNull();
  });

  test("an older saved plan with no segments still draws", () => {
    const old = { ...plan, pots: { ...plan.pots, segments: undefined } } as unknown as Plan;
    show(old);
    expect(screen.getByRole("heading", { name: "Myself" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Goals/ })).toBeNull();
  });

  test("hero renders without Dates", () => {
    show(withPots({ dates: null }));
    expect(screen.getByRole("heading", { name: "Myself" })).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "Dates" })).toBeNull();
    expect(screen.getAllByRole("progressbar", { name: /used$/ })).toHaveLength(1);
  });

  test("0 days left still renders, per day equal to left", () => {
    show(withPots({ myself: { ...pots.myself, days_left: 0, per_day_paise: pots.myself.left_paise } }));
    expect(screen.getByText("₹5,397/day · 0 days left")).toBeTruthy();
  });

  test("tapping Myself opens the working; the words Safe to spend stay out of the page until then", () => {
    show(plan);
    expect(screen.queryByText(/Safe to spend/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /^Myself/ }));
    expect(screen.getByRole("dialog", { name: "Myself" })).toBeTruthy();
    expect(screen.getByText(/₹6,397 Personal left/)).toBeTruthy();
  });

  test("tapping Dates opens the Dates sheet", () => {
    show(plan);
    fireEvent.click(screen.getByRole("button", { name: /^Dates/ }));
    expect(screen.getByRole("dialog", { name: "Dates" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "Open Dates" }).getAttribute("href")).toBe("/joy");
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
  expect(screen.getByRole("progressbar", { name: "Dates used" }).getAttribute("aria-valuenow")).toBe("1204826");
  expect(screen.getByText("₹3,951.74")).toBeTruthy();
  expect(screen.getByText("₹1,775.17 ready now")).toBeTruthy();
  expect(screen.getByText("₹5,124.54 over budget")).toBeTruthy();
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

test("Dates overrun is not also personal overspending", () => {
  show({
    ...plan,
    spending: { ...plan.spending, overspend_paise: 3000, dates: { allowance_paise: 1600000, spent_paise: 1603000, left_paise: -3000 } },
  });
  expect(screen.queryByText(/Review coverage/)).toBeNull();
  expect(screen.getByText("₹30 over budget")).toBeTruthy();
});

test("the combined suggestion shows the offset once and clears for a smaller outing", () => {
  const p = withPots({ dates: { ...pots.dates!, left_paise: 177517, held_back_paise: 217657 } });
  show({
    ...p,
    date_transfer: { reserve: "Kotak", spending: "HDFC", gap_paise: 217657, keep_for_cards_paise: 16800, net_paise: 200857 },
    spending: { ...p.spending, dates: { allowance_paise: 1600000, spent_paise: 1204826, left_paise: 395174 } },
  });
  expect(screen.getByText("₹2,008.57")).toBeTruthy();
  expect(screen.getByText("Kotak → HDFC")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Outing · ₹"), { target: { value: "2350" } });
  expect(screen.queryByText("₹2,008.57")).toBeNull();
  expect(screen.getByText(/₹574.83 more needed/)).toBeTruthy();
});
