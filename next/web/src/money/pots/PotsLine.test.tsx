import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import { PotsLine } from "./PotsLine";
import { pots } from "./testData";

afterEach(cleanup);

const show = (p = pots) =>
  render(
    <MemoryRouter>
      <PotsLine pots={p} />
    </MemoryRouter>,
  );

describe("PotsLine", () => {
  test("Needs left and Savings short with when, each a link", () => {
    show();
    const needs = screen.getByRole("link", { name: "Needs ₹3,000 left" });
    const savings = screen.getByRole("link", { name: "Savings ₹6,839 short, back on track by March" });
    expect(needs.getAttribute("href")).toBe("/money/fixed");
    expect(savings.getAttribute("href")).toBe("/money/accounts#account-kotak");
    expect(savings.className).toContain("text-accent-red");
  });

  test("this month's move is a neutral note, not a shortfall", () => {
    show({ ...pots, savings: { ...pots.savings, gap_paise: 145_000, dipped_paise: 0, back_with_move_paise: 145_000, short_paise: 0, back_on_track_by: null, refill: [] } });
    const savings = screen.getByRole("link", { name: "Savings on track" });
    expect(savings.className).not.toContain("text-accent-red");
    const note = screen.getByText("₹1,450 goes back to savings with this month's move");
    expect(note.className).not.toContain("text-accent-red");
  });

  test("short is the engine's figure, not gap or dipped", () => {
    show({ ...pots, savings: { ...pots.savings, gap_paise: 683_900, dipped_paise: 0, back_with_move_paise: 100_000, short_paise: 583_900 } });
    expect(screen.getByRole("link", { name: /^Savings ₹5,839 short/ }).className).toContain("text-accent-red");
  });

  test("Savings on track in plain ink, with no reserve to link to", () => {
    show({ ...pots, savings: { ...pots.savings, gap_paise: 0, dipped_paise: 0, short_paise: 0, back_on_track_by: null, refill: [], account_id: null } });
    const savings = screen.getByRole("link", { name: "Savings on track" });
    expect(savings.getAttribute("href")).toBe("/money/accounts");
    expect(savings.className).not.toContain("text-accent-red");
  });

  test("short with no refill pace links 'no refill set yet' to Goals", () => {
    show({ ...pots, savings: { ...pots.savings, back_on_track_by: null, refill: [], no_refill_paise: 683_900, no_refill_goal: "Backup" } });
    const savings = screen.getByRole("link", { name: "Savings ₹6,839 short" });
    expect(savings.getAttribute("href")).toBe("/money/accounts#account-kotak");
    expect(screen.getByRole("link", { name: "no refill set yet" }).getAttribute("href")).toBe("/money/goals");
  });
});
