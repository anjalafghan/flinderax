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
    </MemoryRouter>,
  );
const withPots = (over: Partial<Plan["pots"]>) => ({ ...plan, pots: { ...plan.pots, ...over } }) as Plan;

describe("Hero", () => {
  test("headings, and a progress bar per pot with its left and its of", () => {
    show(plan);
    expect(screen.getByRole("heading", { name: "Left to spend until payday" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Myself" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Dates" })).toBeTruthy();
    const bars = screen.getAllByRole("progressbar");
    expect(bars.map((b) => [b.getAttribute("aria-valuenow"), b.getAttribute("aria-valuemax")])).toEqual([
      [String(pots.myself.left_paise), String(pots.myself.of_paise)],
      [String(pots.dates!.left_paise), String(pots.dates!.of_paise)],
    ]);
    expect(screen.getByText("₹5,397 of ₹12,000 left")).toBeTruthy();
    expect(screen.getByText("₹269.85/day · 20 days left")).toBeTruthy();
  });

  test("a held-back note shows only when held_back_paise is above 0", () => {
    const { unmount } = show(plan);
    expect(screen.queryByText(/held back/)).toBeNull();
    unmount();
    show(withPots({ myself: { ...pots.myself, held_back_paise: 1_561_000 } }));
    expect(screen.getByText("₹15,610 held back: HDFC holds less than your allowance")).toBeTruthy();
  });

  test("date travel shows inside Dates only when there is some", () => {
    const { unmount } = show(plan);
    expect(screen.getByText("₹120 on date travel this pay period")).toBeTruthy();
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
    expect(screen.getAllByRole("progressbar")).toHaveLength(1);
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
