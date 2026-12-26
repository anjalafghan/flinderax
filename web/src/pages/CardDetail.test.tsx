import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { CardDetail } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
import { readWhen } from "@/money/cards/api";
import CardDetailPage from "./CardDetail";

afterEach(cleanup);

const card: CardDetail = {
  card_id: "c1", card_name: "Everyday Card", card_bank: "Example Bank", card_primary_color: [0, 0, 0], card_secondary_color: [0, 0, 0],
  last_4_digits: "1234", last_total_due_paise: 750_000, last_delta_paise: 0, statement_day: 5, due_day: 25, credit_limit_paise: null, pay_from_account_id: null,
};

const breakdown = { card_id: "c1", name: "Everyday Card", card_name: "Everyday Card", due_now_paise: 500_000, next_bill_est_paise: 250_000, snapshot_at: new Date().toISOString() };

describe("A card's page", () => {
  test("shows what it owes, the statement due, what is not yet billed and when it was read", async () => {
    mockApi({ "/api/card/get_card": card, "/api/card/breakdown": breakdown, "/api/card/history": { histories: [{ transaction_id: "s1", total_due_input_paise: 750_000, timestamp: "2026-12-01T05:00:00Z" }] } });
    renderPage(<CardDetailPage />, { path: "/money/cards/c1", route: "/money/cards/:id" });
    expect(await screen.findByRole("heading", { name: "Everyday Card", level: 1 })).toBeTruthy();
    const head = screen.getByRole("region", { name: "Everyday Card" });
    expect(head).toHaveTextContent("Owed₹7,500.00");
    expect(await screen.findByText("₹5,000.00")).toBeTruthy();
    expect(head).toHaveTextContent("Not yet billed₹2,500.00");
    expect(head).toHaveTextContent("Readtoday");
    // A card with figures: no starting-balance box.
    fireEvent.click(screen.getByRole("button", { name: "Type in figures" }));
    await waitFor(() => expect((screen.getByLabelText("Which card") as HTMLSelectElement).value).toBe("c1"));
    expect(screen.queryByLabelText("This is what I owed before joy tracked the card")).toBeNull();
  });

  test("a card with no figure yet offers the starting-balance box", async () => {
    mockApi({ "/api/card/get_card": { ...card, last_total_due_paise: 0 }, "/api/card/breakdown": { ...breakdown, snapshot_at: null }, "/api/card/history": { histories: [] } });
    renderPage(<CardDetailPage />, { path: "/money/cards/c1", route: "/money/cards/:id" });
    fireEvent.click(await screen.findByRole("button", { name: "Type in figures" }));
    expect(await screen.findByLabelText("This is what I owed before joy tracked the card")).toBeTruthy();
    expect(screen.getByRole("region", { name: "Everyday Card" })).toHaveTextContent("Readnever");
  });
});

describe("Managing a card", () => {
  test("shows Edit, Delete, the EMIs and the not-posted-yet charges", async () => {
    mockApi({
      "/api/card/get_card": card,
      "/api/card/breakdown": {
        ...breakdown,
        emis: [{ emi_id: "e1", label: "Phone EMI", monthly_paise: 250_000, remaining_principal_paise: 3_000_000, months_left: 12 }],
        pending_charges: [{ charge_id: "p1", label: "Dinner", amount_paise: 80_000, stale: false }],
        stale_pending_paise: 0,
      },
      "/api/card/history": { histories: [] },
      "/api/accounts": [],
    });
    renderPage(<CardDetailPage />, { path: "/money/cards/c1", route: "/money/cards/:id" });
    expect(await screen.findByRole("heading", { name: "EMIs" })).toBeTruthy();
    expect(screen.getByText("Phone EMI")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Not posted yet" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clear Dinner" })).toBeTruthy();
    // Deleting sits inside Edit, away from the figures.
    expect(screen.queryByRole("button", { name: "Delete card" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Edit card" }));
    expect(await screen.findByRole("button", { name: "Delete card" })).toBeTruthy();
    expect((screen.getByRole("form", { name: "Edit Everyday Card" }).querySelector("input") as HTMLInputElement).value).toBe("Everyday Card");
  });
});

describe("readWhen", () => {
  test("words the snapshot's local day", () => {
    const now = new Date(2026, 11, 14, 12, 0);
    expect(readWhen(new Date(2026, 11, 14, 0, 5).toISOString(), now)).toBe("today");
    expect(readWhen(new Date(2026, 11, 13, 23, 55).toISOString(), now)).toBe("yesterday");
    expect(readWhen(new Date(2026, 11, 10, 9, 0).toISOString(), now)).toBe("4 days ago");
    expect(readWhen(new Date(2026, 10, 30, 9, 0).toISOString(), now)).toBe("30 Nov");
  });
});
