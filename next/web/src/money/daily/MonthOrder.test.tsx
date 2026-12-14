import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen, within } from "@testing-library/react";

import type { Step } from "@/services/generated";
import { MonthOrder } from "./MonthOrder";

afterEach(cleanup);

const steps: Step[] = [
  { key: "save", title: "Save", amount_paise: 2_000_000, status: "done", detail: "Moved to Kotak on 2 Dec" },
  { key: "invest", title: "Invest", amount_paise: 1_000_000, status: "todo", detail: "The SIP on 10 Dec" },
  { key: "spend", title: "Spend", amount_paise: 1_250_050, status: "ok", detail: "₹12,500.50 left until 31 Dec" },
];

describe("MonthOrder", () => {
  test("numbers each step and says its state in words, with amount and detail", () => {
    render(<MonthOrder steps={steps} />);
    const items = screen.getAllByRole("listitem");
    expect(items.length).toBe(3);
    const [save, invest, spend] = items as [HTMLElement, HTMLElement, HTMLElement];
    expect(within(save).getByText("1. Save")).toBeTruthy();
    expect(within(save).getByText("Done")).toBeTruthy();
    expect(within(save).getByText("₹20,000")).toBeTruthy();
    expect(within(save).getByText("Moved to Kotak on 2 Dec")).toBeTruthy();
    expect(within(invest).getByText("2. Invest")).toBeTruthy();
    expect(within(invest).getByText("To do")).toBeTruthy();
    expect(within(spend).getByText("3. Spend")).toBeTruthy();
    expect(within(spend).getByText("On track")).toBeTruthy();
    expect(within(spend).getByText("₹12,500.50")).toBeTruthy();
  });

  test("late and over have their own words", () => {
    render(
      <MonthOrder
        steps={[
          { ...steps[0]!, status: "late" },
          { ...steps[1]!, status: "over" },
        ]}
      />,
    );
    expect(screen.getByText("Not seen yet")).toBeTruthy();
    expect(screen.getByText("Over")).toBeTruthy();
  });

  test("with no steps, renders nothing", () => {
    const { container } = render(<MonthOrder steps={[]} />);
    expect(container.textContent).toBe("");
  });
});
