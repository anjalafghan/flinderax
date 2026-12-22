import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import { current as toasts, dismiss } from "@/components/ui/toast";
import type { TxnRow as Txn } from "@/services/generated";
import { renderPage } from "@/test/page";
import { TxnRow } from "./TxnRow";

const realFetch = globalThis.fetch;
type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];

function serve(payees: unknown = { total_uncategorized_paise: 0, covered_paise: 0, payees: [] }, reply: unknown = { status: true, recategorized: 0 }, groceries: unknown = null) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(url.endsWith("/payees/categorize") ? { updated: 3 } : reply), { status: 200 });
    }
    if (url === "/api/money/groceries") return new Response(JSON.stringify(groceries));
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
  test("sends only what changed, the amount as typed (the server reads the rupees)", async () => {
    serve();
    renderPage(<ul><TxnRow t={base} /></ul>);
    fireEvent.click(screen.getByRole("button", { name: /^Category for / }));
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    const form = screen.getByRole("form", { name: "Fix TEA STALL EXAMPLE" });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "150.50" } });
    fireEvent.change(within(form).getByLabelText("Payee"), { target: { value: "CHAI EXAMPLE" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "t1", merchant: "CHAI EXAMPLE", amount: "150.50" });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("a bank row has no Edit", () => {
    serve();
    renderPage(<ul><TxnRow t={{ ...base, source: "sms" }} /></ul>);
    fireEvent.click(screen.getByRole("button", { name: /^Category for / }));
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
  });

  test("a hand-typed card row has no Edit: its amount comes from the card's figures", () => {
    serve();
    renderPage(<ul><TxnRow t={{ ...base, card_id: "c1", account_id: null }} /></ul>);
    fireEvent.click(screen.getByRole("button", { name: /^Category for / }));
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
  });

  test("Remember for this payee rides along with a re-file", async () => {
    serve();
    renderPage(<ul><TxnRow t={base} /></ul>);
    fireEvent.click(screen.getByRole("button", { name: /^Category for / }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Remember for this payee" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Category for TEA STALL EXAMPLE" }), { target: { value: "groceries" } });
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "t1", category: "groceries", remember: true });
  });
});

test("an extra donation changes its funding only", async () => {
  serve();
  renderPage(<ul><TxnRow t={{ ...base, category: "donation", account_side: "spending" }} /></ul>);
  fireEvent.click(screen.getByRole("button", { name: /^Category for / }));
  fireEvent.click(screen.getByRole("button", { name: /Pay from Myself/ }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.body).toEqual({ txn_id: "t1", personal_extra: true });
  expect(posts[0]!.key).toBeTruthy();
});

describe("Household grocery claims", () => {
  for (const [label, choice, credit] of [
    ["Make personal", "personal", false],
    ["Parents repaid", "repaid", true],
    ["Groceries repaid", "clear", true],
  ] as const) {
    test(label, async () => {
      serve(undefined, undefined, {
        outstanding_paise: 12000, restored_paise: 0, advanced_paise: 12000,
        candidates: choice === "repaid" ? ["t1"] : [], advances: credit ? [] : ["t1"], personal: [], unmatched: [], repayments: choice === "clear" ? ["t1"] : [],
      });
      renderPage(<ul><TxnRow t={{ ...base, account_side: "spending", source: "sms",
        direction: credit ? "credit" : "debit", category: credit ? "income" : "groceries" }} /></ul>);
      fireEvent.click(screen.getByRole("button", { name: /^Category for / }));
      fireEvent.click(await screen.findByRole("button", { name: new RegExp(label) }));
      await waitFor(() => expect(posts.length).toBe(1));
      expect(posts[0]!.url).toBe("/api/money/groceries");
      expect(posts[0]!.body).toEqual({ txn_id: "t1", amount_paise: 12000, choice });
      expect(posts[0]!.key).toBeTruthy();
    });
  }
});
