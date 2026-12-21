import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import { MonthLine } from "./MonthLine";

afterEach(cleanup);

const show = (text: string) =>
  render(
    <MemoryRouter>
      <MonthLine text={text} />
    </MemoryRouter>,
  );

describe("MonthLine", () => {
  test("'no refill set yet' links to Goals and the rest stays plain text", () => {
    const { container } = show("Spending is on track; savings are ₹6,839 short — no refill set yet (give Backup a date in Goals to set one).");
    expect(screen.getByRole("link", { name: "no refill set yet" }).getAttribute("href")).toBe("/money/goals");
    expect(container.textContent).toBe("Spending is on track; savings are ₹6,839 short — no refill set yet (give Backup a date in Goals to set one).");
  });

  test("a line without it has no link", () => {
    show("On track: ₹5,397 left for you and ₹16,000 for Dates until 30 Dec.");
    expect(screen.queryByRole("link")).toBeNull();
  });
});
