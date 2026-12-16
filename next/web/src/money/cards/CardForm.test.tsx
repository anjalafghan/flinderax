import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";

import type { CardDetail } from "@/services/generated";
import { AddCard, CardSettings } from "./CardForm";

const realFetch = globalThis.fetch;

const card: CardDetail = {
  card_id: "c1", card_name: "Everyday Card", card_bank: "Example Bank", card_primary_color: [10, 20, 30], card_secondary_color: [40, 50, 60],
  last_4_digits: "1234", last_total_due_paise: 750_000, last_delta_paise: 0, statement_day: 5, due_day: 25, credit_limit_paise: 15_000_050, pay_from_account_id: "hdfc",
};

const ACCOUNTS = [
  { account_id: "hdfc", name: "HDFC", kind: "bank", role: "spending" },
  { account_id: "kotak", name: "Kotak", kind: "bank", role: "reserve" },
  { account_id: "cash1", name: "Wallet", kind: "cash", role: "none" },
];

type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];

beforeEach(() => {
  posts = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST" && !url.endsWith("/get_card")) {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify({ card_id: "new1", status: true }), { status: 200 });
    }
    if (url.startsWith("/api/accounts")) return new Response(JSON.stringify(ACCOUNTS), { status: 200 });
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

function show(ui: React.ReactElement, at = "/money/cards/c1") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[at]}>
        <Routes>
          <Route path="/money/cards/:id" element={ui} />
          <Route path="/money/cards" element={<p>All cards page</p>} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("Card settings", () => {
  test("open with the card as it is; Save sends name, days, pays-from and the limit as typed", async () => {
    show(<CardSettings card={card} />);
    fireEvent.click(screen.getByRole("button", { name: "Card settings" }));
    const form = screen.getByRole("form", { name: "Card settings" });
    expect((within(form).getByRole("textbox", { name: "Name" }) as HTMLInputElement).value).toBe("Everyday Card");
    expect((within(form).getByRole("textbox", { name: "Credit limit (₹)" }) as HTMLInputElement).value).toBe("150000.5");
    expect((within(form).getByRole("spinbutton", { name: "Statement day" }) as HTMLInputElement).value).toBe("5");
    const payFrom = within(form).getByRole("combobox", { name: "Paid from" }) as HTMLSelectElement;
    await waitFor(() => expect(Array.from(payFrom.options).map((o) => o.textContent)).toEqual(["Not set", "HDFC", "Kotak"]));
    expect(payFrom.value).toBe("hdfc");
    fireEvent.change(within(form).getByRole("textbox", { name: "Name" }), { target: { value: "Daily Card" } });
    fireEvent.change(within(form).getByRole("spinbutton", { name: "Due day" }), { target: { value: "28" } });
    fireEvent.change(within(form).getByRole("textbox", { name: "Credit limit (₹)" }), { target: { value: "2,00,000" } });
    fireEvent.change(payFrom, { target: { value: "kotak" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/card/update");
    expect(posts[0]!.body).toEqual({
      card_id: "c1", card_name: "Daily Card", card_bank: "Example Bank", card_primary_color: [10, 20, 30], card_secondary_color: [40, 50, 60],
      last_4_digits: "1234", statement_day: 5, due_day: 28, credit_limit: "2,00,000", pay_from_account_id: "kotak",
    });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("Delete card asks first, then deletes and goes back to the cards", async () => {
    show(<CardSettings card={card} />);
    fireEvent.click(screen.getByRole("button", { name: "Card settings" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete card" }));
    expect(screen.getByText("Delete Everyday Card? Its figures, EMIs and pending charges go too. Payments it pays must be ended or moved first, and its bill paid.")).toBeTruthy();
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Yes, delete it" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/card/delete");
    expect(posts[0]!.body).toEqual({ card_id: "c1" });
    expect(await screen.findByText("All cards page")).toBeTruthy();
  });
});

describe("Add a card", () => {
  test("adds one with what was typed; empty fields are left out", async () => {
    show(<AddCard />, "/money/cards/x");
    fireEvent.click(screen.getByRole("button", { name: "Add a card" }));
    const form = screen.getByRole("form", { name: "Add a card" });
    expect((within(form).getByRole("button", { name: "Add" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(within(form).getByRole("textbox", { name: "Name" }), { target: { value: "Travel Card" } });
    fireEvent.change(within(form).getByRole("textbox", { name: "Bank" }), { target: { value: "Example Bank" } });
    fireEvent.change(within(form).getByRole("spinbutton", { name: "Statement day" }), { target: { value: "12" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/card/create");
    expect(posts[0]!.body).toEqual({ card_name: "Travel Card", card_bank: "Example Bank", card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255], statement_day: 12 });
    await waitFor(() => expect(screen.queryByRole("form", { name: "Add a card" })).toBeNull());
  });
});
