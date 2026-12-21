import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { renderPage } from "@/test/page";
import type { ParseResult } from "./api";
import { PasteText } from "./PasteText";

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown; key: string | null }[];
let answer: ParseResult;

const created: ParseResult = {
  status: "created",
  transaction: {
    txn_id: "t1",
    occurred_on: "2026-12-14",
    direction: "debit",
    amount_paise: 45_000,
    merchant: "Swiggy",
    category: "food",
    card_id: null,
    account_id: "hdfc",
    source_name: "HDFC",
    last4: null,
    source: "alert",
    created_at: "2026-12-14T10:00:00Z",
    category_locked: false,
    on_statement: false,
    note: null,
  } as unknown as NonNullable<ParseResult["transaction"]>,
  balance_updated: { account_name: "HDFC", balance_paise: 1_234_500 },
  hint: null,
};

beforeEach(() => {
  posts = [];
  answer = created;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") {
      posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(answer), { status: 200 });
    }
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const paste = (text: string) => fireEvent.change(screen.getByLabelText("Bank text"), { target: { value: text } });

describe("PasteText", () => {
  test("paste then Read posts the text and says what was added", async () => {
    renderPage(<PasteText />);
    paste("  Rs 450 debited from HDFC to Swiggy  ");
    fireEvent.click(screen.getByRole("button", { name: "Read" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/parse");
    expect(posts[0]!.body).toEqual({ text: "Rs 450 debited from HDFC to Swiggy" });
    expect(posts[0]!.key).toBeTruthy();
    expect(await screen.findByText("Added: Swiggy, ₹450 on 14 Dec, Eating out.")).toBeTruthy();
    expect(screen.getByText("HDFC balance is now ₹12,345")).toBeTruthy();
  });

  test("a text already recorded says so", async () => {
    answer = { status: "duplicate", transaction: null, balance_updated: null, hint: null };
    renderPage(<PasteText />);
    paste("Rs 450 debited");
    fireEvent.click(screen.getByRole("button", { name: "Read" }));
    expect(await screen.findByText("Already recorded.")).toBeTruthy();
  });

  test("a text joy can't read says what to do", async () => {
    answer = { status: "unrecognized", transaction: null, balance_updated: null, hint: null };
    renderPage(<PasteText />);
    paste("hello");
    fireEvent.click(screen.getByRole("button", { name: "Read" }));
    expect(await screen.findByText("Couldn't read that text. Paste the whole bank message.")).toBeTruthy();
  });

  test("an empty paste is refused", () => {
    renderPage(<PasteText />);
    const read = screen.getByRole("button", { name: "Read" }) as HTMLButtonElement;
    expect(read.disabled).toBe(true);
    paste("   ");
    expect(read.disabled).toBe(true);
    fireEvent.click(read);
    expect(posts.length).toBe(0);
  });
});
