import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import type { BillSplit, CardOut, LedgerAction } from "@/services/generated";
import { renderPage } from "@/test/page";
import { BillSheet } from "./BillSheet";

afterEach(cleanup);

const split: BillSplit = {
  total_due_paise: 1_000_000,
  emi_paise: 381_500,
  emi_from_savings_paise: 0,
  payments_held_paise: 0,
  card_spending_paise: 618_500,
  already_moved_paise: 0,
  to_move_paise: 618_500,
  due_date: "2026-12-13",
};

function show(bill_split: BillSplit, next = 0) {
  const card = { name: "Main Card", bill_split, next_bill_est_paise: next, next_due_date: "2027-01-13" } as CardOut;
  const ledger = { parts: [{ amount_paise: bill_split.to_move_paise }, { amount_paise: next }] } as LedgerAction;
  renderPage(<BillSheet card={card} ledger={ledger} home="Kotak" onClose={() => {}} />);
}

describe("BillSheet", () => {
  test("shows the bill: total due, the EMI part held, the card spending to move, the due date", async () => {
    show(split);
    expect(await screen.findByText("Total due")).toBeTruthy();
    expect(screen.getByText("₹10,000")).toBeTruthy();
    expect(await screen.findByText("EMI already in Kotak")).toBeTruthy();
    expect(screen.getByText("₹3,815")).toBeTruthy();
    expect(screen.getByText("Card spending")).toBeTruthy();
    expect(screen.getAllByText("₹6,185").length).toBeGreaterThan(0);
    expect(screen.getByText(/Due 13 Dec/)).toBeTruthy();
  });

  test("a paused EMI is paid from savings; card-paid payments are held too", async () => {
    const paused = { ...split, emi_paise: 0, emi_from_savings_paise: 381_500, payments_held_paise: 244_400, card_spending_paise: 374_100, to_move_paise: 374_100 };
    show(paused);
    expect(await screen.findByText("EMI from savings")).toBeTruthy();
    expect(screen.getByText("Other payments covered in Kotak")).toBeTruthy();
    expect(screen.getByText("₹2,444")).toBeTruthy();
    expect(screen.queryByText(/EMI already in/)).toBeNull();
    expect(screen.getAllByText("₹3,741").length).toBeGreaterThan(0);
  });

  test("a combined transfer separates the two bills", () => {
    show(split, 200_000);
    expect(screen.getByText(/Due 13 Jan/)).toBeTruthy();
    expect(screen.getAllByText("₹2,000").length).toBe(2);
    expect(screen.getByText(/Due 13 Dec/)).toBeTruthy();
  });
});
