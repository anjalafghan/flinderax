import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import { mockApi, renderPage } from "@/test/page";

import type { Plan } from "@/services/generated";
import { SafeHero } from "./SafeHero";
import { StatusCard } from "./StatusCard";
import { hdfc, plan } from "./testData";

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

describe("StatusCard", () => {
  test("says Review plan, the days to payday, and where the balance came from", () => {
    mockApi({});
    renderPage(<StatusCard plan={plan} bank={hdfc} updatedAt={0} />);
    expect(screen.getByRole("heading", { name: "Review plan" })).toBeTruthy();
    expect(screen.getByText("20 days to payday · 30 Dec")).toBeTruthy();
    expect(screen.getByText(/HDFC from bank text/)).toBeTruthy();
  });

  test("a green plan with nothing short says On track", () => {
    const good = { ...plan, status: "green", pots: { ...plan.pots, savings: { ...plan.pots.savings, short_paise: 0 } }, spending: { ...plan.spending, overspend_paise: 0 } } as Plan;
    mockApi({});
    renderPage(<StatusCard plan={good} bank={hdfc} updatedAt={0} />);
    expect(screen.getByRole("heading", { name: "On track" })).toBeTruthy();
  });
});
