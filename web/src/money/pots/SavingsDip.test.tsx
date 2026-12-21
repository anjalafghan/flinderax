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
    expect(screen.getByRole("link", { name: "Kotak is ₹6,839 short" }).getAttribute("href")).toBe("/money/accounts#account-kotak");
  });

  test("a dip with no pace says so", () => {
    show({ ...pots.savings, back_on_track_by: null, refill: [], no_refill_paise: 683_900, no_refill_goal: "Backup" });
    const link = screen.getByRole("link", { name: /no refill set yet/ });
    expect(link.textContent).toBe("no refill set yet (give Backup a date in Goals to set one)");
    expect(link.getAttribute("href")).toBe("/money/goals");
  });

  test("no refill set yet links to Goals", () => {
    show({ ...pots.savings, back_on_track_by: null, refill: [], no_refill_paise: 683_900, no_refill_goal: "Backup" });
    expect(screen.getByRole("link", { name: /^no refill set yet/ }).getAttribute("href")).toBe("/money/goals");
  });

  test("a gap that all goes back with the move is neutral, with no red link", () => {
    show({ ...pots.savings, gap_paise: 145_000, dipped_paise: 0, back_with_move_paise: 145_000, short_paise: 0, back_on_track_by: null, refill: [] });
    expect(screen.getByRole("heading", { name: "₹1,450 goes back to savings with this month's move" })).toBeTruthy();
    expect(screen.queryByText(/short/)).toBeNull();
  });

  test("the short link uses short_paise", () => {
    show({ ...pots.savings, back_with_move_paise: 100_000, short_paise: 583_900 });
    expect(screen.getByRole("link", { name: "Kotak is ₹5,839 short" })).toBeTruthy();
    expect(screen.getByText("₹1,000 goes back to savings with this month's move")).toBeTruthy();
  });

  test("nothing when there is no gap and no dip", () => {
    const { container } = show({ ...pots.savings, gap_paise: 0, dipped_paise: 0, short_paise: 0, back_on_track_by: null, refill: [] });
    expect(container.textContent).toBe("");
  });
});
