import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import type { Plan } from "@/services/generated";
import { SafeHero } from "./SafeHero";
import { plan } from "./testData";

afterEach(cleanup);

const show = (p: Plan) =>
  render(
    <MemoryRouter>
      <SafeHero plan={p} />
    </MemoryRouter>
  );

describe("SafeHero", () => {
  test("the total, a day, a week and the days left come from the plan", () => {
    show(plan);
    expect(screen.getByRole("heading", { name: "Safe to spend" })).toBeTruthy();
    expect(screen.getAllByText("₹5,397").length).toBeGreaterThan(0);
    expect(screen.getByText("in total, until 30 Dec")).toBeTruthy();
    expect(screen.getByText("₹269.85")).toBeTruthy();
    expect(screen.getByText("₹2,698.50")).toBeTruthy();
    expect(screen.getByRole("img", { name: "20 of 30 days left" })).toBeTruthy();
    expect(screen.getByRole("progressbar", { name: "Pay period" }).getAttribute("aria-valuetext")).toBe("Day 10 of 30");
  });

  test("the working lists each term, signed, and the result", () => {
    show(plan);
    expect(screen.getByText("Personal left")).toBeTruthy();
    expect(screen.getByText("− ₹1,000")).toBeTruthy();
    expect(screen.getByText("Safe to spend", { selector: "span" })).toBeTruthy();
  });

  test("a day shows as one day left", () => {
    show({ ...plan, period: { ...plan.period, days_left: 1 } } as Plan);
    expect(screen.getByText("day left")).toBeTruthy();
  });
});
