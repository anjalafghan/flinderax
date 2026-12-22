import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import { current as toasts, dismiss } from "@/components/ui/toast";
import type { TxnRow } from "@/services/generated";
import { pickers } from "@/money/picker/fixtures";
import { renderPage } from "@/test/page";
import { shiftMonth } from "@/money/format";
import { todayIst } from "@/utils/day";
import TransactionsPage from "./Transactions";

const realFetch = globalThis.fetch;

/** A row as the server sends it: an HDFC or card debit with its ready picker (made by the Rust picker rules) and the pot it starts on. */
function row(over: Partial<TxnRow>): TxnRow {
  const t: TxnRow = {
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
    account_side: "spending",
    suggested_category: null,
    guess: null,
    picker: null,
    ...over,
  };
  const bank = t.direction === "debit" && (t.account_side === "spending" || t.account_side === "card");
  return bank ? { ...t, guess: over.guess ?? "myself", picker: over.picker ?? pickers.bank_rows[t.txn_id] ?? null } : t;
}

// Newest first, as the server sends them.
const ROWS: TxnRow[] = [
  row({ txn_id: "tea", occurred_on: "2026-11-12", merchant: "TEA STALL EXAMPLE", amount_paise: 12_000, source: "manual", source_name: "Wallet", category: "food", category_locked: true }),
  row({ txn_id: "dinner", occurred_on: "2026-11-11", merchant: "CAFE EXAMPLE", amount_paise: 45_000, category: "dates", note: "DATE FOOD", on_statement: true, source: "paste", guess: "date" }),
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
  // A toast outlives its test (it sits in a module store), so another file would find its Undo.
  for (const n of toasts()) dismiss(n.id);
  cleanup();
  globalThis.fetch = realFetch;
});

/** A row's category is its one control: it opens what can be done with the row. */
const openRow = (item: HTMLElement) => {
  fireEvent.click(within(item).getByRole("button", { name: /^Category for / }));
  return item;
};
const rowNames = () => screen.getAllByRole("listitem").map((li) => li.getAttribute("aria-label"));

describe("Transactions", () => {
  test("the month's rows, newest first, with the note, amount, source and kind", async () => {
    serve();
    renderPage(<TransactionsPage />);
    expect(await screen.findByRole("heading", { name: "Spending", level: 1 })).toBeTruthy();
    await screen.findByText("Tea Stall Example");
    expect(rowNames()).toEqual(["TEA STALL EXAMPLE", "CAFE EXAMPLE", "Unknown payee", "ZQX EXAMPLE", "DEMO CORP"]);
    const dinner = screen.getByRole("listitem", { name: "CAFE EXAMPLE" });
    expect(within(dinner).getByText("Example Bank · DATE FOOD")).toBeTruthy();
    expect(within(dinner).getByText("−₹450")).toBeTruthy();
    // One control on a closed row.
    expect(within(dinner).getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["Category for CAFE EXAMPLE: Dates"]);
    // Two payments of one day share its heading.
    expect(screen.getAllByRole("heading", { level: 3 }).map((h) => h.textContent)).toEqual(["Thu, 12 Nov", "Wed, 11 Nov", "Tue, 10 Nov", "Sun, 1 Nov"]);
    expect(within(openRow(dinner)).getByText("Statement")).toBeTruthy();
    expect(within(screen.getByRole("listitem", { name: "DEMO CORP" })).getByText("+₹50,000")).toBeTruthy();
    expect(within(openRow(screen.getByRole("listitem", { name: "DEMO CORP" }))).getByText("Bank text")).toBeTruthy();
    expect(within(openRow(screen.getByRole("listitem", { name: "ZQX EXAMPLE" }))).getByText("Pasted")).toBeTruthy();
    const tea = openRow(screen.getByRole("listitem", { name: "TEA STALL EXAMPLE" }));
    expect(within(tea).getByText("By hand")).toBeTruthy();
    expect(within(tea).getByText("Wallet")).toBeTruthy();
    expect(within(tea).getByRole("img", { name: "Category fixed by hand" })).toBeTruthy();
    // This month by default.
    expect(gets.some((g) => g === `/api/ingest/transactions?month=${todayIst().slice(0, 7)}`)).toBe(true);
  });

  test("Uncategorised shows only uncategorised rows; Dates shows dates and date travel", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("Tea Stall Example");
    fireEvent.click(screen.getByRole("button", { name: "Uncategorised" }));
    expect(rowNames()).toEqual(["ZQX EXAMPLE"]);
    expect(screen.getByRole("button", { name: "Uncategorised" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Dates" }));
    expect(rowNames()).toEqual(["CAFE EXAMPLE", "Unknown payee"]);
    fireEvent.click(screen.getByRole("button", { name: "All" }));
    expect(rowNames().length).toBe(5);
  });

  test("search finds a payee, a note or an amount; account and category narrow the list", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("Tea Stall Example");
    const search = screen.getByRole("searchbox", { name: "Search payee or amount" });
    fireEvent.change(search, { target: { value: "cafe" } });
    expect(rowNames()).toEqual(["CAFE EXAMPLE"]);
    fireEvent.change(search, { target: { value: "date food" } });
    expect(rowNames()).toEqual(["CAFE EXAMPLE"]);
    // ₹450 and ₹50,000: typed with or without commas or the rupee sign.
    fireEvent.change(search, { target: { value: "450" } });
    expect(rowNames()).toEqual(["CAFE EXAMPLE"]);
    fireEvent.change(search, { target: { value: "₹50,000" } });
    expect(rowNames()).toEqual(["DEMO CORP"]);
    fireEvent.change(search, { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Filter" }));
    const account = screen.getByRole("combobox", { name: "Account or card" }) as HTMLSelectElement;
    expect(Array.from(account.options).map((o) => o.textContent)).toEqual(["Every account", "Example Bank", "Wallet"]);
    fireEvent.change(account, { target: { value: "Wallet" } });
    expect(rowNames()).toEqual(["TEA STALL EXAMPLE"]);
    fireEvent.change(account, { target: { value: "" } });
    const category = screen.getByRole("combobox", { name: "Category" }) as HTMLSelectElement;
    // Only the categories this month has.
    expect(Array.from(category.options).map((o) => o.textContent)).toEqual(["Every category", "Date travel", "Dates", "Eating out", "Income", "Uncategorised"]);
    fireEvent.change(category, { target: { value: "food" } });
    expect(rowNames()).toEqual(["TEA STALL EXAMPLE"]);
    expect(screen.getByText("1 shown")).toBeTruthy();
  });

  test("an empty filter says so", async () => {
    serve([ROWS[0]!]);
    renderPage(<TransactionsPage />);
    await screen.findByText("Tea Stall Example");
    fireEvent.click(screen.getByRole("button", { name: "Uncategorised" }));
    expect(screen.getByText("Nothing uncategorised this month.")).toBeTruthy();
  });

  test("a commute payee the server suggests is the first category chip: Office travel? with one tap; nothing is refiled until then (O-5)", async () => {
    const uts = row({ txn_id: "uts", merchant: "Indian Railways UTS", category: "travel", suggested_category: "office_travel" });
    serve([uts, ROWS[3]!]);
    renderPage(<TransactionsPage />);
    const item = await screen.findByRole("listitem", { name: "Indian Railways UTS" });
    openRow(item);
    const chips = within(within(item).getByRole("group", { name: "Categories for Indian Railways UTS" })).getAllByRole("button");
    expect(chips[0]!.textContent).toBe("Office travel?");
    expect(within(item).getByRole("button", { name: "My travel" }).getAttribute("aria-pressed")).toBe("true");
    expect(within(screen.getByRole("listitem", { name: "ZQX EXAMPLE" })).queryByRole("button", { name: /\?$/ })).toBeNull();
    expect(posts.length).toBe(0);
    fireEvent.click(within(item).getByRole("button", { name: "Office travel?" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "uts", category: "office_travel" });
    expect(posts[0]!.key).toBeTruthy();
    // Filed: the row closes and says so.
    await waitFor(() => expect(within(item).queryByRole("group")).toBeNull());
    expect(within(item).getByRole("button", { name: "Category for Indian Railways UTS: Office travel" })).toBeTruthy();
  });

  test("choosing a category from More… posts update with an Idempotency-Key", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("ZQX Example");
    const item = openRow(screen.getByRole("listitem", { name: "ZQX EXAMPLE" }));
    fireEvent.click(within(item).getByRole("button", { name: "More…" }));
    fireEvent.change(within(item).getByRole("combobox", { name: "Category for ZQX EXAMPLE" }), { target: { value: "household" } });
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "odd", category: "household" });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("an HDFC row defaults to Just spending with the category chips; a chip files it and Undo files it back", async () => {
    serve();
    renderPage(<TransactionsPage />);
    const item = openRow(await screen.findByRole("listitem", { name: "ZQX EXAMPLE" }));
    const pots = within(within(item).getByRole("group", { name: "What was it? ZQX EXAMPLE" })).getAllByRole("button");
    expect(pots.map((b) => b.textContent)).toEqual(["Just spending", "A date", "Saved or invested"]);
    // A goal and a bill appear once there is one to name (the server leaves them out until then).
    expect(pots[0]!.getAttribute("aria-pressed")).toBe("true");
    expect(within(item).getByRole("group", { name: "Categories for ZQX EXAMPLE" })).toBeTruthy();
    fireEvent.click(within(item).getByRole("button", { name: "Groceries" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "odd", category: "groceries" });
    const note = await waitFor(() => {
      const n = toasts().find((x) => x.title === "Filed under Groceries");
      if (!n) throw new Error("no toast yet");
      return n;
    });
    // The toast's Undo runs outside a React event, so it is wrapped in act like a click would be.
    await act(async () => note.action!.onClick());
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.body).toEqual({ txn_id: "odd", category: "uncategorized" });
  });

  test("a second tap on a chip while the filing is pending sends nothing, even after a pause", async () => {
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      if (init?.method === "POST") {
        posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
        return new Promise<Response>(() => {});
      }
      return new Response(JSON.stringify(String(input).startsWith("/api/ingest/transactions") ? [ROWS[3]!] : []), { status: 200 });
    }) as unknown as typeof fetch;
    renderPage(<TransactionsPage />);
    const item = openRow(await screen.findByRole("listitem", { name: "ZQX EXAMPLE" }));
    fireEvent.click(within(item).getByRole("button", { name: "Groceries" }));
    await waitFor(() => expect((within(item).getByRole("button", { name: "Shopping" }) as HTMLButtonElement).disabled).toBe(true));
    await act(() => new Promise((r) => setTimeout(r, 400)));
    fireEvent.click(within(item).getByRole("button", { name: "Shopping" }));
    expect(posts.length).toBe(1);
  });

  test("A date files the row under Dates; a DATE note defaults to it", async () => {
    serve();
    renderPage(<TransactionsPage />);
    const item = openRow(await screen.findByRole("listitem", { name: "CAFE EXAMPLE" }));
    // This row's note says DATE FOOD.
    expect(within(item).getByRole("button", { name: "A date" }).getAttribute("aria-pressed")).toBe("true");
    expect(within(item).getByRole("button", { name: "Just spending" }).getAttribute("aria-pressed")).toBe("false");
    const note = row({ txn_id: "n", merchant: "CAFE TWO", note: "DATE dinner Bastian", category: "food", guess: "date" });
    cleanup();
    serve([note]);
    renderPage(<TransactionsPage />);
    const two = openRow(await screen.findByRole("listitem", { name: "CAFE TWO" }));
    expect(within(two).getByRole("button", { name: "A date" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(within(two).getByRole("button", { name: "A date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "n", category: "dates" });
  });

  test("a card row behaves like an HDFC row; credits and other rows keep the plain select", async () => {
    const card = row({ txn_id: "c", merchant: "CARD SHOP", account_side: "card", category: "shopping" });
    serve([card, ROWS[4]!, row({ txn_id: "rd", merchant: "RD DEBIT", account_side: "other", category: "investments" })]);
    renderPage(<TransactionsPage />);
    const item = openRow(await screen.findByRole("listitem", { name: "CARD SHOP" }));
    expect(within(item).getByRole("button", { name: "Just spending" }).getAttribute("aria-pressed")).toBe("true");
    expect(within(item).getByRole("button", { name: "Shopping" }).getAttribute("aria-pressed")).toBe("true");
    for (const name of ["DEMO CORP", "RD DEBIT"]) {
      const plain = openRow(screen.getByRole("listitem", { name }));
      expect(within(plain).queryByRole("button", { name: "Just spending" })).toBeNull();
      expect(within(plain).getByRole("combobox", { name: `Category for ${name}` })).toBeTruthy();
    }
  });

  test("a goal bought from an HDFC row marks it bought, from the spending account", async () => {
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (init?.method === "POST") {
        posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
        return new Response("{}", { status: 200 });
      }
      // The server builds the goal list from the want goals (a need goal is never offered on a bank row).
      if (url.startsWith("/api/ingest/transactions")) return new Response(JSON.stringify([{ ...ROWS[3]!, picker: pickers.bank_odd_goals }]), { status: 200 });
      return new Response("[]", { status: 200 });
    }) as unknown as typeof fetch;
    renderPage(<TransactionsPage />);
    const item = openRow(await screen.findByRole("listitem", { name: "ZQX EXAMPLE" }));
    fireEvent.click(await within(item).findByRole("button", { name: "A goal" }));
    fireEvent.change(within(item).getByRole("combobox", { name: "What you saved for" }), { target: { value: "want:shoes" } });
    fireEvent.click(within(item).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/wants/bought");
    expect(posts[0]!.body).toEqual({ goal_id: "shoes", price_paise: 5_000, paid_from: { from: "spending" } });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("Delete shows only on rows typed by hand, and asks first", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("Tea Stall Example");
    for (const item of screen.getAllByRole("listitem")) openRow(item);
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

  test("Edit fixes a hand-typed payment's amount (as typed, in rupees), day and payee in one write", async () => {
    serve();
    renderPage(<TransactionsPage />);
    const tea = openRow(await screen.findByRole("listitem", { name: "TEA STALL EXAMPLE" }));
    // Only a row typed by hand (not a card entry) can be fixed.
    expect(screen.getAllByRole("button", { name: "Edit" }).length).toBe(1);
    fireEvent.click(within(tea).getByRole("button", { name: "Edit" }));
    const form = within(tea).getByRole("form", { name: "Fix TEA STALL EXAMPLE" });
    const amount = within(form).getByRole("textbox", { name: "Amount (₹)" }) as HTMLInputElement;
    expect(amount.value).toBe("120");
    expect((within(form).getByLabelText("Day") as HTMLInputElement).value).toBe("2026-11-12");
    fireEvent.change(amount, { target: { value: "1,250.50" } });
    fireEvent.change(within(form).getByLabelText("Day"), { target: { value: "2026-11-11" } });
    fireEvent.change(within(form).getByRole("textbox", { name: "Payee" }), { target: { value: "CORNER TEA" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/transactions/update");
    expect(posts[0]!.body).toEqual({ txn_id: "tea", amount: "1,250.50", occurred_on: "2026-11-11", merchant: "CORNER TEA" });
    expect(posts[0]!.key).toBeTruthy();
    await waitFor(() => expect(within(tea).queryByRole("form")).toBeNull());
  });

  test("Edit sends only what changed, and Cancel sends nothing", async () => {
    serve();
    renderPage(<TransactionsPage />);
    const tea = openRow(await screen.findByRole("listitem", { name: "TEA STALL EXAMPLE" }));
    fireEvent.click(within(tea).getByRole("button", { name: "Edit" }));
    fireEvent.click(within(tea).getByRole("button", { name: "Cancel" }));
    expect(within(tea).queryByRole("form")).toBeNull();
    fireEvent.click(within(tea).getByRole("button", { name: "Edit" }));
    fireEvent.change(within(tea).getByRole("textbox", { name: "Amount (₹)" }), { target: { value: "99" } });
    fireEvent.click(within(tea).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "tea", amount: "99" });
  });

  test("Remember for this payee files with remember and says how many others it updated", async () => {
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (init?.method === "POST") {
        posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
        return new Response(JSON.stringify({ status: true, recategorized: 3 }), { status: 200 });
      }
      if (url.startsWith("/api/ingest/transactions")) return new Response(JSON.stringify(ROWS), { status: 200 });
      return new Response("[]", { status: 200 });
    }) as unknown as typeof fetch;
    renderPage(<TransactionsPage />);
    const item = openRow(await screen.findByRole("listitem", { name: "ZQX EXAMPLE" }));
    // No payee, nothing to remember.
    expect(within(openRow(screen.getByRole("listitem", { name: "Unknown payee" }))).queryByRole("checkbox")).toBeNull();
    const remember = within(item).getByRole("checkbox", { name: "Remember for this payee" }) as HTMLInputElement;
    expect(remember.checked).toBe(false);
    fireEvent.click(remember);
    fireEvent.click(within(item).getByRole("button", { name: "Groceries" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "odd", category: "groceries", remember: true });
    await waitFor(() => {
      if (!toasts().some((x) => x.title === "Filed under Groceries, and 3 others from ZQX Example")) throw new Error("no toast yet");
    });
  });

  test("a long month shows 40 payments, then more when asked", async () => {
    serve(Array.from({ length: 55 }, (_, i) => row({ txn_id: `n${i}`, merchant: `SHOP ${i}` })));
    renderPage(<TransactionsPage />);
    await screen.findByText("Shop 0");
    expect(rowNames().length).toBe(40);
    fireEvent.click(screen.getByRole("button", { name: "Show 15 more" }));
    expect(rowNames().length).toBe(55);
    expect(screen.queryByRole("button", { name: /^Show \d+ more$/ })).toBeNull();
  });

  test("the month picker goes back, and never past this month", async () => {
    serve();
    renderPage(<TransactionsPage />);
    await screen.findByText("Tea Stall Example");
    const now = todayIst().slice(0, 7);
    expect((screen.getByRole("button", { name: "Next month" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Previous month" }));
    await waitFor(() => expect(gets).toContain(`/api/ingest/transactions?month=${shiftMonth(now, -1)}`));
    expect((screen.getByRole("button", { name: "Next month" }) as HTMLButtonElement).disabled).toBe(false);
  });
});

test("several payments are ticked and filed together; one a filter hides is not", async () => {
  serve();
  renderPage(<TransactionsPage />);
  fireEvent.click(await screen.findByRole("button", { name: "Choose several" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Choose ZQX EXAMPLE, ₹50" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Choose CAFE EXAMPLE, ₹450" }));
  expect(screen.getByText("2 chosen")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Search payee or amount"), { target: { value: "zqx" } });
  expect(screen.getByText("1 chosen")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Category for the chosen payments"), { target: { value: "food" } });
  fireEvent.click(screen.getByRole("button", { name: "File" }));
  await waitFor(() => expect(posts.map((p) => [p.url, p.body])).toEqual([["/api/ingest/transactions/file", { txn_ids: ["odd"], category: "food" }]]));
  expect(await screen.findByRole("button", { name: /^Category for ZQX/ })).toBeTruthy();
});
