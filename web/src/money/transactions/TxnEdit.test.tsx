import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { useState } from "react";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { current as toasts, dismiss } from "@/components/ui/toast";
import type { TxnRow as Txn } from "@/services/generated";
import { renderPage } from "@/test/page";
import { TxnForm } from "./TxnForm";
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

const open = (t: Txn, onDone = () => {}) => renderPage(<TxnForm t={t} onDone={onDone} />);
const save = () => fireEvent.click(screen.getByRole("button", { name: "Save" }));
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

describe("A payment's row", () => {
  test("is one button that says the payee, amount and category", () => {
    let opened = "";
    renderPage(<ul><TxnRow t={base} onOpen={(t) => (opened = t.txn_id)} /></ul>);
    fireEvent.click(screen.getByRole("button", { name: "Tea Stall Example, ₹120, Eating out" }));
    expect(opened).toBe("t1");
  });
});

describe("Edit a hand-typed payment", () => {
  test("one Save sends only what changed, the amount as typed (the server reads the rupees)", async () => {
    serve();
    let closed = false;
    open(base, () => (closed = true));
    type("Amount (₹)", "150.50");
    type("Payee", "CHAI EXAMPLE");
    type("Category", "groceries");
    save();
    await waitFor(() => expect(closed).toBe(true));
    expect(posts.length).toBe(1);
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "t1", merchant: "CHAI EXAMPLE", amount: "150.50", category: "groceries" });
    expect(posts[0]!.key).toBeTruthy();
    expect(toasts().some((n) => n.title === "Saved")).toBe(true);
  });

  test("while typed text is unsaved, Delete waits; it asks once", async () => {
    serve();
    open(base);
    const del = () => screen.getByRole("button", { name: "Delete" });
    type("Payee", "CHAI EXAMPLE");
    expect(screen.getByText("Save what you changed first.")).toBeTruthy();
    expect(del().closest("fieldset")!.disabled).toBe(true);
    type("Payee", "TEA STALL EXAMPLE");
    expect(del().closest("fieldset")!.disabled).toBe(false);
    fireEvent.click(del());
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: /^Delete\?/ }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/delete");
  });

  test("a refetch keeps what was typed", () => {
    serve();
    function Refetched() {
      const [paise, setPaise] = useState(base.amount_paise);
      return (
        <>
          <button type="button" onClick={() => setPaise(99_900)}>Land</button>
          <TxnForm t={{ ...base, amount_paise: paise }} onDone={() => {}} />
        </>
      );
    }
    renderPage(<Refetched />);
    type("Amount (₹)", "150");
    fireEvent.click(screen.getByRole("button", { name: "Land" }));
    expect((screen.getByLabelText("Amount (₹)") as HTMLInputElement).value).toBe("150");
  });

  test("a bank payment has no fields and no Delete", () => {
    serve();
    open({ ...base, source: "sms" });
    expect(screen.queryByRole("form")).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete" })).toBeNull();
  });

  test("a card entry's amount and day come from the card: only its payee and category change", () => {
    serve();
    open({ ...base, card_id: "c1", account_id: null });
    expect(screen.queryByLabelText("Amount (₹)")).toBeNull();
    expect(screen.queryByLabelText("Day")).toBeNull();
    expect(screen.getByLabelText("Payee")).toBeTruthy();
  });

  test("Remember for this payee comes first and rides along with a re-file", async () => {
    serve();
    open({ ...base, source: "sms" });
    fireEvent.click(screen.getByRole("checkbox", { name: "Remember for this payee" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Category for TEA STALL EXAMPLE" }), { target: { value: "groceries" } });
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "t1", category: "groceries", remember: true });
  });
});

test("marking a goal bought closes the form", async () => {
  serve();
  let closed = false;
  open({ ...base, source: "sms", account_side: "spending", guess: "goal", picker: [
    { pot: "goal", label: "A goal", finish: "list", write: null, options: [{ value: "g1", label: "Kite", write: { route: "goal", body: { goal_id: "g1", txn_id: "t1" } } }] },
  ] as never }, () => (closed = true));
  fireEvent.change(screen.getByRole("combobox", { name: "What you saved for" }), { target: { value: "g1" } });
  save();
  await waitFor(() => expect(closed).toBe(true));
});

test("an extra donation changes its funding only", async () => {
  serve();
  open({ ...base, source: "sms", category: "donation", account_side: "spending" });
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
      open({ ...base, account_side: "spending", source: "sms", direction: credit ? "credit" : "debit", category: credit ? "income" : "groceries" });
      fireEvent.click(await screen.findByRole("button", { name: new RegExp(label) }));
      await waitFor(() => expect(posts.length).toBe(1));
      expect(posts[0]!.url).toBe("/api/money/groceries");
      expect(posts[0]!.body).toEqual({ txn_id: "t1", amount_paise: 12000, choice });
      expect(posts[0]!.key).toBeTruthy();
    });
  }
});

test("filing a payment closes the form", async () => {
  serve();
  let closed = false;
  open({ ...base, source: "sms", direction: "credit" }, () => (closed = true));
  fireEvent.change(screen.getByLabelText("Category for TEA STALL EXAMPLE"), { target: { value: "food" } });
  await waitFor(() => expect(closed).toBe(true));
  expect(posts[0]?.body).toMatchObject({ txn_id: base.txn_id, category: "food" });
});
