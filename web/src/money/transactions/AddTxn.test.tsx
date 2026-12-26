import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { renderPage } from "@/test/page";
import { AddTxn } from "./AddTxn";
import { todayIst } from "@/utils/day";

const realFetch = globalThis.fetch;

type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];
let closed: boolean[];

function serve(reply: { status: number; body: unknown } = { status: 200, body: { txn_id: "new1" } }) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }
    if (url.startsWith("/api/accounts"))
      return new Response(
        JSON.stringify([
          { account_id: "bank1", name: "Example Bank", kind: "bank" },
          { account_id: "cash1", name: "Wallet", kind: "cash" },
        ]),
        { status: 200 },
      );
    if (url.startsWith("/api/card/get_all_cards")) return new Response(JSON.stringify({ cards: [{ card_id: "card1", card_name: "Example Card" }] }), { status: 200 });
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
  closed = [];
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

async function open() {
  renderPage(<AddTxn onClose={(added) => closed.push(added)} />);
  await screen.findByRole("option", { name: "Wallet" });
}

describe("Add a transaction", () => {
  test("posts the rupees as typed, today, paid, on the cash account by default", async () => {
    serve();
    await open();
    expect((screen.getByLabelText("Day") as HTMLInputElement).value).toBe(todayIst());
    // Bank accounts are not offered: their payments come by text or statement.
    expect(screen.queryByRole("option", { name: "Example Bank" })).toBeNull();
    fireEvent.change(screen.getByLabelText("Amount (₹)"), { target: { value: "1,200.50" } });
    fireEvent.change(screen.getByLabelText("Payee"), { target: { value: "Tea stall" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/create");
    expect(posts[0]!.body).toEqual({
      occurred_on: todayIst(),
      direction: "debit",
      amount: "1,200.50",
      merchant: "Tea stall",
      category: "food",
      account_id: "cash1",
    });
    expect(posts[0]!.key).toBeTruthy();
    await waitFor(() => expect(closed).toEqual([true]));
  });

  test("received, on a card, in another category", async () => {
    serve();
    await open();
    fireEvent.click(screen.getByRole("button", { name: "Received" }));
    fireEvent.change(screen.getByLabelText("Amount (₹)"), { target: { value: "300" } });
    fireEvent.change(screen.getByLabelText("Category"), { target: { value: "refund" } });
    fireEvent.change(screen.getByLabelText("Account or card"), { target: { value: "card:card1" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ occurred_on: todayIst(), direction: "credit", amount: "300", category: "refund", card_id: "card1" });
  });

  test("no amount, no submit", async () => {
    serve();
    await open();
    expect((screen.getByRole("button", { name: "Add" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Amount (₹)"), { target: { value: "   " } });
    expect((screen.getByRole("button", { name: "Add" }) as HTMLButtonElement).disabled).toBe(true);
  });

  test("the server's refusal is shown", async () => {
    serve({ status: 422, body: { code: "invalid", message: "That amount didn't look right.", field: null } });
    await open();
    fireEvent.change(screen.getByLabelText("Amount (₹)"), { target: { value: "12.345" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(await screen.findByText("That amount didn't look right.")).toBeTruthy();
  });
});
