import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { CardDetail, EmiRow, PendingRow } from "@/services/generated";
import { renderPage } from "@/test/page";
import { CardForm } from "./CardForm";
import { Emis } from "./Emis";
import { History } from "./History";
import { Pending } from "./Pending";
import { fromHex, toHex } from "./api";

const realFetch = globalThis.fetch;
type Post = { url: string; body: Record<string, unknown> };
let posts: Post[];

beforeEach(() => {
  posts = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST" && url !== "/api/card/history") {
      posts.push({ url, body: JSON.parse(String(init.body)) as Record<string, unknown> });
      return new Response("{}", { status: 200 });
    }
    if (url === "/api/accounts") return new Response(JSON.stringify([{ account_id: "a1", name: "Salary" }]), { status: 200 });
    if (url === "/api/card/history") return new Response(JSON.stringify({ histories: [{ transaction_id: "s1", total_due_input_paise: 100, timestamp: "2026-12-01T05:00:00Z" }] }), { status: 200 });
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const card: CardDetail = {
  card_id: "c1", card_name: "Everyday", card_bank: "Bank", card_primary_color: [255, 0, 0], card_secondary_color: [0, 0, 255],
  last_4_digits: "1234", last_total_due_paise: 0, last_delta_paise: 0, statement_day: 5, due_day: 25, credit_limit_paise: 150_000_00, pay_from_account_id: "a1",
};

describe("colours", () => {
  test("hex and [r, g, b] round trip", () => {
    expect(toHex([255, 0, 128])).toBe("#ff0080");
    expect(fromHex("#ff0080")).toEqual([255, 0, 128]);
  });
});

describe("The card form", () => {
  test("adds a card with the limit in rupees as typed and the colours as [r, g, b]", async () => {
    renderPage(<CardForm onDone={() => {}} />);
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Travel" } });
    fireEvent.change(screen.getByLabelText("Bank"), { target: { value: "HDFC" } });
    fireEvent.change(screen.getByLabelText("Last 4 digits"), { target: { value: "9876" } });
    fireEvent.change(screen.getByLabelText("Statement day"), { target: { value: "3" } });
    fireEvent.change(screen.getByLabelText("Due day"), { target: { value: "20" } });
    fireEvent.change(screen.getByLabelText("Credit limit (₹)"), { target: { value: "1,50,000" } });
    fireEvent.change(screen.getByLabelText("Card colour"), { target: { value: "#102030" } });
    fireEvent.click(screen.getByRole("button", { name: "Add card" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/card/create");
    expect(posts[0]!.body).toMatchObject({
      card_name: "Travel", card_bank: "HDFC", last_4_digits: "9876", statement_day: 3, due_day: 20, credit_limit: "1,50,000",
      card_primary_color: [16, 32, 48],
    });
    expect(posts[0]!.body.card_id).toBeUndefined();
    // "Not set" leaves the account out, so the card's payments keep theirs.
    expect(posts[0]!.body.pay_from_account_id).toBeUndefined();
  });

  test("refuses a bad day before sending", () => {
    renderPage(<CardForm onDone={() => {}} />);
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Travel" } });
    fireEvent.change(screen.getByLabelText("Due day"), { target: { value: "40" } });
    fireEvent.click(screen.getByRole("button", { name: "Add card" }));
    expect(screen.getByRole("alert")).toHaveTextContent("between 1 and 31");
    expect(posts.length).toBe(0);
  });

  test("edits a card pre-filled, sending its id", async () => {
    renderPage(<CardForm card={card} onDone={() => {}} />);
    expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe("Everyday");
    expect((screen.getByLabelText("Credit limit (₹)") as HTMLInputElement).value).toBe("150000");
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Daily" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/card/update");
    expect(posts[0]!.body).toMatchObject({ card_id: "c1", card_name: "Daily", credit_limit: "150000", card_primary_color: [255, 0, 0], pay_from_account_id: "a1" });
  });
});

const emi: EmiRow = { emi_id: "e1", label: "Phone", monthly_paise: 250_000, remaining_principal_paise: 3_000_000, months_left: 12 };

describe("EMIs", () => {
  test("lists, adds, edits and deletes", async () => {
    renderPage(<Emis cardId="c1" emis={[emi]} />);
    expect(screen.getByRole("listitem")).toHaveTextContent("Phone");
    expect(screen.getByRole("listitem")).toHaveTextContent("₹2,500.00 / month");

    fireEvent.click(screen.getByRole("button", { name: "Add an EMI" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Laptop" } });
    fireEvent.change(screen.getByLabelText("Each month (₹)"), { target: { value: "1000" } });
    fireEvent.change(screen.getByLabelText("Still owed (₹)"), { target: { value: "5000" } });
    fireEvent.change(screen.getByLabelText("Months left"), { target: { value: "5" } });
    fireEvent.click(screen.getByRole("button", { name: "Add EMI" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toEqual({ url: "/api/card/emi/create", body: { card_id: "c1", label: "Laptop", monthly: "1000", remaining_principal: "5000", months_left: 5 } });

    fireEvent.click(screen.getByRole("button", { name: "Edit Phone" }));
    fireEvent.change(screen.getByLabelText("Months left"), { target: { value: "11" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.url).toBe("/api/card/emi/update");
    expect(posts[1]!.body).toMatchObject({ emi_id: "e1", months_left: 11, monthly: "2500", remaining_principal: "30000" });

    const del = screen.getByRole("button", { name: "Delete Phone" });
    fireEvent.click(del);
    expect(posts.length).toBe(2);
    fireEvent.click(del);
    await waitFor(() => expect(posts.length).toBe(3));
    expect(posts[2]).toEqual({ url: "/api/card/emi/delete", body: { emi_id: "e1" } });
  });
});

const charge: PendingRow = { charge_id: "p1", label: "Dinner", amount_paise: 80_000, stale: true };

describe("Not posted yet", () => {
  test("lists, adds and clears a charge, and says what is old", async () => {
    renderPage(<Pending cardId="c1" charges={[charge]} stalePaise={80_000} />);
    expect(screen.getByRole("listitem")).toHaveTextContent("Dinner");
    expect(screen.getByText(/₹800.00 is old/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Add a charge" }));
    fireEvent.change(screen.getByLabelText("What for"), { target: { value: "Petrol" } });
    fireEvent.change(screen.getByLabelText("Amount (₹)"), { target: { value: "500.50" } });
    fireEvent.click(screen.getByRole("button", { name: "Add charge" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toEqual({ url: "/api/card/pending/create", body: { card_id: "c1", label: "Petrol", amount: "500.50" } });

    fireEvent.click(screen.getByRole("button", { name: "Clear Dinner" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]).toEqual({ url: "/api/card/pending/clear", body: { charge_id: "p1" } });
  });
});

describe("Clear history", () => {
  test("asks first, then resets the card", async () => {
    renderPage(<History cardId="c1" />);
    fireEvent.click(await screen.findByRole("button", { name: "Tidy up" }));
    const btn = await screen.findByRole("button", { name: "Clear history" });
    fireEvent.click(btn);
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: /Clear all figures/ }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toEqual({ url: "/api/card/reset", body: { card_id: "c1" } });
  });
});
