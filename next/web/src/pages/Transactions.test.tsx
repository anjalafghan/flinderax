import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { TxnRow } from "@/services/generated";
import { renderPage } from "@/test/page";
import { shiftMonth, todayIst } from "@/money/transactions/api";
import TransactionsPage from "./Transactions";

const realFetch = globalThis.fetch;

function row(over: Partial<TxnRow>): TxnRow {
  return {
    txn_id: "t",
    occurred_on: "2026-11-10",
    direction: "debit",
    amount_paise: 10_000,
    merchant: "CAFE EXAMPLE",
    category: "food",
    card_id: null,
    account_id: "acc1",
    source_name: "Example Bank",
    last4: null,
    source: "sms",
    created_at: "2026-11-10T06:00:00Z",
    category_locked: false,
    on_statement: false,
    note: null,
    account_kind: "spending",
    suggested_category: null,
    ...over,
  };
}

// Newest first, as the server sends them.
const ROWS: TxnRow[] = [
  row({ txn_id: "tea", occurred_on: "2026-11-12", merchant: "TEA STALL EXAMPLE", amount_paise: 12_000, source: "manual", source_name: "Wallet", category: "food", category_locked: true }),
  row({ txn_id: "dinner", occurred_on: "2026-11-11", merchant: "CAFE EXAMPLE", amount_paise: 45_000, category: "dates", note: "DATE FOOD", on_statement: true, source: "paste" }),
  row({ txn_id: "cab", occurred_on: "2026-11-11", merchant: null, amount_paise: 30_000, category: "date_travel", source: "sms" }),
  row({ txn_id: "odd", occurred_on: "2026-11-10", merchant: "ZQX EXAMPLE", amount_paise: 5_000, category: "uncategorized", source: "paste" }),
  row({ txn_id: "pay", occurred_on: "2026-11-01", merchant: "DEMO CORP", amount_paise: 5_000_000, direction: "credit", category: "income", source: "email" }),
];

type Post = { url: string; body: unknown; key: string | null };
let posts: Post[];
let gets: string[];

function serve(rows: TxnRow[] = ROWS) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify({ status: true, recategorized: 0 }), { status: 200 });
    }
    gets.push(url);
    if (url.startsWith("/api/ingest/transactions")) return new Response(JSON.stringify(rows), { status: 200 });
    if (url.startsWith("/api/accounts")) return new Response(JSON.stringify([{ account_id: "cash1", name: "Wallet", kind: "cash" }]), { status: 200 });
    if (url.startsWith("/api/card/get_all_cards")) return new Response(JSON.stringify({ cards: [] }), { status: 200 });
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
  gets = [];
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const rowNames = () => screen.getAllByRole("listitem").map((li) => li.getAttribute("aria-label"));

describe("Transactions", () => {
  test("the month's rows, newest first, with the note, amount, source and kind", async () => {
    serve();
    renderPage(<TransactionsPage />);
    expect(await screen.findByRole("heading", { name: "Transactions", level: 1 })).toBeTruthy();
    await screen.findByText("TEA STALL EXAMPLE");
    expect(rowNames()).toEqual(["TEA STALL EXAMPLE", "CAFE EXAMPLE", "Unknown payee", "ZQX EXAMPLE", "DEMO CORP"]);
    const dinner = screen.getByRole("listitem", { name: "CAFE EXAMPLE" });
    expect(within(dinner).getByText("DATE FOOD")).toBeTruthy();
    expect(within(dinner).getByText("−₹450")).toBeTruthy();
    expect(within(dinner).getByText("Statement")).toBeTruthy();
    expect(within(screen.getByRole("listitem", { name: "DEMO CORP" })).getByText("+₹50,000")).toBeTruthy();
    expect(within(screen.getByRole("listitem", { name: "DEMO CORP" })).getByText("Bank text")).toBeTruthy();
    expect(within(screen.getByRole("listitem", { name: "ZQX EXAMPLE" })).getByText("Pasted")).toBeTruthy();
    const tea = screen.getByRole("listitem", { name: "TEA STALL EXAMPLE" });
    expect(within(tea).getByText("By hand")).toBeTruthy();
    expect(within(tea).getByText("Wallet")).toBeTruthy();
    expect(within(tea).getByRole("img", { name: "Category fixed by hand" })).toBeTruthy();
    // This month by default.
    expect(gets.some((g) => g === `/api/ingest/transactions?month=${todayIst().slice(0, 7)}`)).toBe(true);
  });

  test("Uncategorised shows only uncategorised rows; Dates shows dates and date travel", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("TEA STALL EXAMPLE");
    fireEvent.click(screen.getByRole("button", { name: "Uncategorised" }));
    expect(rowNames()).toEqual(["ZQX EXAMPLE"]);
    expect(screen.getByRole("button", { name: "Uncategorised" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Dates" }));
    expect(rowNames()).toEqual(["CAFE EXAMPLE", "Unknown payee"]);
    fireEvent.click(screen.getByRole("button", { name: "All" }));
    expect(rowNames().length).toBe(5);
  });

  test("an empty filter says so", async () => {
    serve([ROWS[0]!]);
    renderPage(<TransactionsPage />);
    await screen.findByText("TEA STALL EXAMPLE");
    fireEvent.click(screen.getByRole("button", { name: "Uncategorised" }));
    expect(screen.getByText("Nothing uncategorised this month.")).toBeTruthy();
  });

  test("a commute payee the server suggests offers Office travel? with one tap; nothing is refiled until then (O-5)", async () => {
    const uts = row({ txn_id: "uts", merchant: "Indian Railways UTS", category: "transport", suggested_category: "office_travel" });
    serve([uts, ROWS[3]!]);
    renderPage(<TransactionsPage />);
    const item = await screen.findByRole("listitem", { name: "Indian Railways UTS" });
    expect((within(item).getByRole("combobox", { name: "Category for Indian Railways UTS" }) as HTMLSelectElement).value).toBe("transport");
    expect(within(screen.getByRole("listitem", { name: "ZQX EXAMPLE" })).queryByRole("button", { name: /\?$/ })).toBeNull();
    expect(posts.length).toBe(0);
    fireEvent.click(within(item).getByRole("button", { name: "Office travel?" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "uts", category: "office_travel" });
    expect(posts[0]!.key).toBeTruthy();
    expect(within(item).queryByRole("button", { name: "Office travel?" })).toBeNull();
    expect((within(item).getByRole("combobox", { name: "Category for Indian Railways UTS" }) as HTMLSelectElement).value).toBe("office_travel");
  });

  test("choosing a category posts update with an Idempotency-Key", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("ZQX EXAMPLE");
    fireEvent.change(screen.getByRole("combobox", { name: "Category for ZQX EXAMPLE" }), { target: { value: "groceries" } });
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "odd", category: "groceries" });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("Delete shows only on rows typed by hand, and asks first", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("TEA STALL EXAMPLE");
    expect(screen.getAllByRole("button", { name: "Delete" }).length).toBe(1);
    const tea = screen.getByRole("listitem", { name: "TEA STALL EXAMPLE" });
    fireEvent.click(within(tea).getByRole("button", { name: "Delete" }));
    expect(within(tea).getByText("Delete this transaction? Its balance change goes too.")).toBeTruthy();
    expect(posts.length).toBe(0);
    fireEvent.click(within(tea).getByRole("button", { name: "Yes, delete" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/delete");
    expect(posts[0]!.body).toEqual({ txn_id: "tea" });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("the month picker goes back, and never past this month", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("TEA STALL EXAMPLE");
    const now = todayIst().slice(0, 7);
    expect((screen.getByRole("button", { name: "Next month" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Previous month" }));
    await waitFor(() => expect(gets).toContain(`/api/ingest/transactions?month=${shiftMonth(now, -1)}`));
    expect((screen.getByRole("button", { name: "Next month" }) as HTMLButtonElement).disabled).toBe(false);
  });
});
