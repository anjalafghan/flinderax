import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import type { BillSplit } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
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

const breakdown = (bill_split: BillSplit | null) => ({ card_id: "main", name: "Main Card", card_name: "Main Card", pay_from_account_id: "kotak", bill_split });

describe("BillSheet", () => {
  test("shows the bill: total due, the EMI part held, the card spending to move, the due date", async () => {
    mockApi({ "/api/card/breakdown": breakdown(split), "/api/accounts": [{ account_id: "kotak", name: "Kotak", kind: "bank" }] });
    renderPage(<BillSheet cardId="main" onClose={() => {}} />);
    expect(await screen.findByText("Total due")).toBeTruthy();
    expect(screen.getByText("₹10,000")).toBeTruthy();
    expect(await screen.findByText("EMI part, already in Kotak")).toBeTruthy();
    expect(screen.getByText("₹3,815")).toBeTruthy();
    expect(screen.getByText("Card spending, to move")).toBeTruthy();
    expect(screen.getAllByText("₹6,185").length).toBeGreaterThan(0);
    expect(screen.getByText("Due 13 Dec")).toBeTruthy();
  });

  test("a paused EMI is paid from savings; card-paid payments are held too", async () => {
    const paused = { ...split, emi_paise: 0, emi_from_savings_paise: 381_500, payments_held_paise: 244_400, card_spending_paise: 374_100, to_move_paise: 374_100 };
    mockApi({ "/api/card/breakdown": breakdown(paused), "/api/accounts": [{ account_id: "kotak", name: "Kotak", kind: "bank" }] });
    renderPage(<BillSheet cardId="main" onClose={() => {}} />);
    expect(await screen.findByText("EMI part, from savings in Kotak this month")).toBeTruthy();
    expect(screen.getByText("Paid on the card, already in Kotak")).toBeTruthy();
    expect(screen.getByText("₹2,444")).toBeTruthy();
    expect(screen.queryByText(/EMI part, already in/)).toBeNull();
    expect(screen.getAllByText("₹3,741").length).toBeGreaterThan(0);
  });

  test("a card without its days asks for them", async () => {
    mockApi({ "/api/card/breakdown": breakdown(null), "/api/accounts": [] });
    renderPage(<BillSheet cardId="main" onClose={() => {}} />);
    expect(await screen.findByText(/set the card's statement and due days/i)).toBeTruthy();
  });
});
