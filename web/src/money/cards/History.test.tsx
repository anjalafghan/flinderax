import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { HistoryOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import { History } from "./History";

const realFetch = globalThis.fetch;

const history: HistoryOut = {
  histories: [
    { transaction_id: "s2", total_due_input_paise: 800_000, timestamp: "2026-12-10T05:00:00Z" },
    { transaction_id: "s1", total_due_input_paise: 750_000, timestamp: "2026-12-01T05:00:00Z" },
  ],
};

type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];

function serve(deleteReply: { status: number; body: unknown }) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (url === "/api/card/history") return new Response(JSON.stringify(history), { status: 200 });
    if (init?.method === "POST") {
      const headers = new Headers(init.headers);
      posts.push({ url, body: JSON.parse(String(init.body)) as Record<string, unknown>, key: headers.get("Idempotency-Key") });
      return new Response(JSON.stringify(deleteReply.body), { status: deleteReply.status });
    }
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("A card's history", () => {
  test("lists each figure, newest first, with its day and outstanding", async () => {
    serve({ status: 200, body: {} });
    renderPage(<History cardId="card1" />);
    const items = await screen.findAllByRole("listitem");
    expect(items.length).toBe(2);
    expect(items[0]).toHaveTextContent("₹8,000.00");
    expect(items[0]).toHaveTextContent("10 Dec");
    expect(items[1]).toHaveTextContent("₹7,500.00");
  });

  test("delete asks first, sends a key, and shows the server's refusal as is", async () => {
    const refusal = "This is the balance the card's spending is counted from, so it can't be deleted";
    serve({ status: 422, body: { code: "unprocessable", message: refusal, field: null } });
    renderPage(<History cardId="card1" />);
    const items = await screen.findAllByRole("listitem");
    fireEvent.click(screen.getByRole("button", { name: "Tidy up" }));
    const del = within(items[1]!).getByRole("button", { name: "Delete" });
    fireEvent.click(del);
    expect(posts.length).toBe(0);
    fireEvent.click(within(items[1]!).getByRole("button", { name: "Delete this figure?" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/card/delete_transaction", body: { card_id: "card1", transaction_id: "s1" } });
    expect(posts[0]!.key).toBeTruthy();
    expect(await screen.findByRole("alert")).toHaveTextContent(refusal);
  });
});
