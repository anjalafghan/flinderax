import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import { current as toasts, dismiss } from "@/components/ui/toast";
import type { TxnRow as Txn } from "@/services/generated";
import { renderPage } from "@/test/page";
import { TxnRow } from "./TxnRow";
import { UncategorisedPayees } from "./UncategorisedPayees";

const realFetch = globalThis.fetch;
type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];

function serve(payees: unknown = { total_uncategorized_paise: 0, covered_paise: 0, payees: [] }, reply: unknown = { status: true, recategorized: 0 }) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(url.endsWith("/payees/categorize") ? { updated: 3 } : reply), { status: 200 });
    }
    if (url.startsWith("/api/ingest/payees")) return new Response(JSON.stringify(payees), { status: 200 });
    return new Response("[]", { status: 200 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
});
afterEach(() => {
  for (const n of toasts()) dismiss(n.id);
  cleanup();
  globalThis.fetch = realFetch;
});

const base: Txn = {
  txn_id: "t1",
  occurred_on: "2026-11-10",
  direction: "debit",
  amount_paise: 12_000,
  merchant: "TEA STALL EXAMPLE",
  category: "food",
  card_id: null,
  account_id: "cash1",
  source_name: "Wallet",
  last4: null,
  source: "manual",
  created_at: "2026-11-10T06:00:00Z",
  category_locked: false,
  on_statement: false,
  note: null,
  account_side: "cash",
  suggested_category: null,
  guess: null,
  picker: null,
};

describe("Edit a hand-typed row", () => {
  test("sends only what changed, the amount as paise", async () => {
    serve();
    renderPage(<ul><TxnRow t={base} /></ul>);
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    const form = screen.getByRole("form", { name: "Edit this transaction" });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "150.50" } });
    fireEvent.change(within(form).getByLabelText("Payee"), { target: { value: "CHAI EXAMPLE" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "t1", merchant: "CHAI EXAMPLE", amount_paise: 15_050 });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("a bank row has no Edit", () => {
    serve();
    renderPage(<ul><TxnRow t={{ ...base, source: "sms" }} /></ul>);
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
  });

  test("Remember for this payee rides along with a re-file", async () => {
    serve();
    renderPage(<ul><TxnRow t={base} /></ul>);
    fireEvent.click(screen.getByRole("checkbox", { name: "Remember for this payee" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Category for TEA STALL EXAMPLE" }), { target: { value: "groceries" } });
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "t1", category: "groceries", remember: true });
  });
});

describe("Uncategorised payees", () => {
  const list = {
    total_uncategorized_paise: 90_000,
    covered_paise: 90_000,
    payees: [{ payee: "ZQX EXAMPLE", count: 3, paise: 90_000, last_on: "2026-11-10", share_bps: 10_000, suggestion: null, sample: "UPI-ZQX" }],
  };

  test("files every row of a payee, with the remember rule", async () => {
    serve(list);
    renderPage(<UncategorisedPayees />);
    const line = await screen.findByRole("group", { name: "ZQX EXAMPLE" });
    expect((within(line).getByRole("button", { name: "File all" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(within(line).getByRole("combobox"), { target: { value: "shopping" } });
    fireEvent.click(within(line).getByRole("checkbox", { name: "Remember for this payee" }));
    fireEvent.click(within(line).getByRole("button", { name: "File all" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/payees/categorize");
    expect(posts[0]!.body).toEqual({ payee: "ZQX EXAMPLE", category: "shopping", remember: true });
  });

  test("says when nothing waits, and re-files imported rows and says what changed", async () => {
    serve(undefined, { status: true, recategorized: 4 });
    renderPage(<UncategorisedPayees />);
    expect(await screen.findByText("No payee is waiting for a category.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Re-file imported rows" }));
    expect(await screen.findByText("4 imported rows re-filed.")).toBeTruthy();
    expect(posts[0]!.url).toBe("/api/ingest/recategorize");
  });
});
