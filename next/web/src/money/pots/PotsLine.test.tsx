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
    expect(savings.getAttribute("href")).toBe("/money#account-kotak");
    expect(savings.className).toContain("text-accent-red");
  });

  test("Savings on track in plain ink, with no reserve to link to", () => {
    show({ ...pots, savings: { ...pots.savings, gap_paise: 0, dipped_paise: 0, back_on_track_by: null, refill: [], account_id: null } });
    const savings = screen.getByRole("link", { name: "Savings on track" });
    expect(savings.getAttribute("href")).toBe("/money");
    expect(savings.className).not.toContain("text-accent-red");
  });
});
