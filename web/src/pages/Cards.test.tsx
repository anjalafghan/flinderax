import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, within } from "@testing-library/react";

import type { CardList } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
import CardsPage from "./Cards";

afterEach(cleanup);

const list: CardList = {
  cards: [
    { card_id: "c1", card_name: "Everyday Card", card_bank: "Example Bank", card_primary_color: 0, card_secondary_color: 0, last_total_due_paise: 750_000, last_delta_paise: 50_000, last_4_digits: "1234", credit_limit_paise: 3_000_000 },
    { card_id: "c2", card_name: "Travel Card", card_bank: "Other Bank", card_primary_color: 0, card_secondary_color: 0, last_total_due_paise: 250_050, last_delta_paise: -10_000, last_4_digits: null, credit_limit_paise: null },
  ],
  total_due_paise: 1_000_050,
};

describe("Cards", () => {
  test("lists each card with what it owes and its change, the total, and links to its page", async () => {
    // The list carries each limit: no card is read on its own.
    mockApi({ "/api/card/get_all_cards": list });
    renderPage(<CardsPage />);
    expect(await screen.findByRole("heading", { name: "Cards", level: 1 })).toBeTruthy();
    expect(await screen.findByText("₹10,000.50 due across your cards")).toBeTruthy();
    const cards = screen.getAllByRole("listitem");
    expect(cards.length).toBe(2);
    expect(cards[0]).toHaveTextContent("Everyday Card");
    expect(cards[0]).toHaveTextContent("Example Bank");
    expect(cards[0]).toHaveTextContent("•• 1234");
    expect(cards[0]).toHaveTextContent("Owed ₹7,500.00");
    expect(cards[0]).toHaveTextContent("+₹500.00");
    expect(cards[1]).toHaveTextContent("Owed ₹2,500.50");
    expect(cards[1]).toHaveTextContent("−₹100.00");
    expect(within(cards[0]!).getByRole("link", { name: /Everyday Card/ }).getAttribute("href")).toBe("/money/cards/c1");
    expect(within(cards[1]!).getByRole("link", { name: /Travel Card/ }).getAttribute("href")).toBe("/money/cards/c2");
    expect(await within(cards[0]!).findByText("25% of ₹30,000.00 limit used")).toBeTruthy();
  });

  test("with no cards it says so", async () => {
    mockApi({ "/api/card/get_all_cards": { cards: [], total_due_paise: 0 } });
    renderPage(<CardsPage />);
    expect(await screen.findByText("No cards yet.")).toBeTruthy();
  });
});

describe("Add a card", () => {
  test("the button opens the form and Cancel closes it", async () => {
    mockApi({ "/api/card/get_all_cards": { cards: [], total_due_paise: 0 }, "/api/accounts": [] });
    renderPage(<CardsPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add a card" }));
    expect(screen.getByRole("form", { name: "Add a card" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("form", { name: "Add a card" })).toBeNull();
  });
});
