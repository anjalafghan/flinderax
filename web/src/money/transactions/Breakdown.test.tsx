import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, within } from "@testing-library/react";

import type { SpendingBreakdown } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
import { Breakdown } from "./Breakdown";

afterEach(cleanup);

const B: SpendingBreakdown = {
  start: "2026-12-01",
  until: "2027-01-01",
  end: "2026-12-31",
  in_paise: 5_000_000,
  out_paise: 160_000,
  refunds_paise: 5_000,
  net_paise: 4_840_000,
  before: { by: "2026-11-22", paise: 200_000, average_paise: 150_000, cards_from: "2026-11-11" },
  categories: [
    { category: "shopping", label: "Shopping", paise: 90_000, count: 1, share_bps: 5625 },
    { category: "food", label: "Eating out", paise: 50_000, count: 2, share_bps: 3125 },
    { category: "groceries", label: "Groceries", paise: 10_000, count: 1, share_bps: 625 },
    { category: "uncategorized", label: "Uncategorised", paise: 6_000, count: 1, share_bps: 375 },
    { category: "cards", label: "On cards", paise: 3_000, count: 0, share_bps: 187 },
    { category: "from_reserve", label: "From the reserve", paise: 1_000, count: 0, share_bps: 62 },
  ],
  groups: [
    { key: "me", label: "Me", paise: 90_000, count: 1, share_bps: 5625, before_paise: 50_000, categories: [{ category: "shopping", label: "Shopping", paise: 90_000, count: 1, share_bps: 5625 }] },
    {
      key: "food",
      label: "Food",
      paise: 60_000,
      count: 3,
      share_bps: 3750, before_paise: 50_000,
      categories: [
        { category: "food", label: "Eating out", paise: 50_000, count: 2, share_bps: 3125 },
        { category: "groceries", label: "Groceries", paise: 10_000, count: 1, share_bps: 625 },
      ],
    },
    { key: "uncategorized", label: "Uncategorised", paise: 6_000, count: 1, share_bps: 375, before_paise: 50_000, categories: [{ category: "uncategorized", label: "Uncategorised", paise: 6_000, count: 1, share_bps: 375 }] },
    { key: "cards", label: "On cards", paise: 3_000, count: 0, share_bps: 187, before_paise: 50_000, categories: [{ category: "cards", label: "On cards", paise: 3_000, count: 0, share_bps: 187 }] },
    { key: "from_reserve", label: "From the reserve", paise: 1_000, count: 0, share_bps: 62, before_paise: 50_000, categories: [{ category: "from_reserve", label: "From the reserve", paise: 1_000, count: 0, share_bps: 62 }] },
  ],
  payees: [
    { payee: "SHOP EXAMPLE", paise: 90_000, count: 1 },
    { payee: "CAFE EXAMPLE", paise: 60_000, count: 2 },
  ],
  months: [
    { month: "2026-11", in_paise: 0, out_paise: 70_000, in_bps: 0, out_bps: 140 },
    { month: "2026-12", in_paise: 5_000_000, out_paise: 160_000, in_bps: 10_000, out_bps: 320 },
  ],
};

describe("Spending breakdown", () => {
  test("shows the server's figures: in and out, per category, top payees and the months", async () => {
    mockApi({ "/api/ingest/spending": B });
    renderPage(<Breakdown />);
    const panel = await screen.findByRole("region", { name: "This pay period" });
    expect(within(panel).getByText("1–31 Dec")).toBeTruthy();
    expect(within(panel).getByText("You've spent ₹400 less than at this point last period (₹2,000 by 22 Nov). The last three periods averaged ₹1,500 by this point. Joy has read your cards only since 11 Nov, so card spending before that isn't counted.")).toBeTruthy();
    expect(within(panel).getByText("₹50,000")).toBeTruthy();
    expect(within(panel).getByText("₹1,600")).toBeTruthy();
    expect(within(panel).getByText("₹48,400")).toBeTruthy();
    expect(within(panel).getByText("₹50 refunded")).toBeTruthy();
    const groups = within(panel).getByRole("list", { name: "By category" });
    const items = within(groups).getAllByRole("button");
    expect(items.map((b) => b.getAttribute("aria-label"))).toEqual(["Me ₹900", "Food ₹600", "Uncategorised ₹60", "On cards ₹30", "From the reserve ₹10"]);
    const payees = within(panel).getByRole("list", { name: "Top payees" });
    expect(within(payees).getAllByRole("listitem").map((li) => li.getAttribute("aria-label"))).toEqual(["SHOP EXAMPLE ₹900", "CAFE EXAMPLE ₹600"]);
    const months = within(panel).getByRole("list", { name: "Last 6 months" });
    // The bars read the transactions, not the plan: "Money out", not "Spent".
    expect(within(months).getAllByRole("listitem").map((li) => li.getAttribute("aria-label"))).toEqual(["Nov: money in ₹0, money out ₹700", "Dec: money in ₹50,000, money out ₹1,600"]);
    const legend = within(panel).getByRole("list", { name: "What the bars show" });
    expect(within(legend).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["Money in", "Money out"]);
  });

  test("a group opens to its tags (S7-T4)", async () => {
    mockApi({ "/api/ingest/spending": B });
    renderPage(<Breakdown />);
    const food = await screen.findByRole("button", { name: "Food ₹600" });
    expect(food.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("list", { name: "Food tags" })).toBeNull();
    fireEvent.click(food);
    expect(food.getAttribute("aria-expanded")).toBe("true");
    const tags = screen.getByRole("list", { name: "Food tags" });
    expect(within(tags).getAllByRole("listitem").map((li) => li.getAttribute("aria-label"))).toEqual(["Eating out ₹500", "Groceries ₹100"]);
    expect(food.className).toContain("min-h-11");
  });

  test("nothing spent yet says so", async () => {
    mockApi({ "/api/ingest/spending": { ...B, out_paise: 0, categories: [], groups: [], payees: [] } });
    renderPage(<Breakdown />);
    expect(await screen.findByText("Nothing spent yet this pay period.")).toBeTruthy();
  });
});
