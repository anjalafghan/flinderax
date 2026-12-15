import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import { SavingsDip } from "./SavingsDip";
import { pots } from "./testData";

afterEach(cleanup);

const show = (s = pots.savings) =>
  render(
    <MemoryRouter>
      <SavingsDip savings={s} accountName="Kotak" />
    </MemoryRouter>,
  );

describe("SavingsDip", () => {
  test("one row per refill month and the date it is back", () => {
    show();
    expect(screen.getByText("Jan ₹8,000")).toBeTruthy();
    expect(screen.getByText("Feb ₹8,000")).toBeTruthy();
    expect(screen.getByText("back on track by March")).toBeTruthy();
    expect(screen.getByRole("link", { name: "Kotak is ₹6,839 short" }).getAttribute("href")).toBe("/money#account-kotak");
  });

  test("a dip with no pace says so", () => {
    show({ ...pots.savings, back_on_track_by: null, refill: [], no_refill_paise: 683_900, no_refill_goal: "Backup" });
    const link = screen.getByRole("link", { name: /no refill set yet/ });
    expect(link.textContent).toBe("no refill set yet (give Backup a date in Goals to set one)");
    expect(link.getAttribute("href")).toBe("/money/goals");
  });

  test("nothing when there is no gap and no dip", () => {
    const { container } = show({ ...pots.savings, gap_paise: 0, dipped_paise: 0, back_on_track_by: null, refill: [] });
    expect(container.textContent).toBe("");
  });
});
