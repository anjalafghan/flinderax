import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { renderPage } from "@/test/page";
import type { Inbox } from "./api";
import { UnreadTexts } from "./UnreadTexts";

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown; key: string | null }[];
let inbox: Inbox;

const two: Inbox = {
  count: 2,
  items: [
    { alert_id: "a1", text: "Your a/c XX12 is debited for Rs 300", source: "sms", received_at: "2026-12-12T06:00:00Z" },
    { alert_id: "a2", text: "Payment of INR 99 to NETFLIX", source: "email", received_at: "2026-12-10T06:00:00Z" },
  ],
  by_bank: [],
};

beforeEach(() => {
  posts = [];
  inbox = two;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") {
      const body = JSON.parse(String(init.body)) as { alert_id: string };
      posts.push({ url: String(input), body, key: new Headers(init.headers).get("Idempotency-Key") });
      inbox = { ...inbox, count: inbox.count - 1, items: inbox.items.filter((i) => i.alert_id !== body.alert_id) };
      return new Response(JSON.stringify({ status: true }), { status: 200 });
    }
    return new Response(JSON.stringify(inbox), { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("UnreadTexts", () => {
  test("lists each text with its day", async () => {
    renderPage(<UnreadTexts />);
    expect(await screen.findByText("Your a/c XX12 is debited for Rs 300")).toBeTruthy();
    expect(screen.getByText("Payment of INR 99 to NETFLIX")).toBeTruthy();
    expect(screen.getByText("12 Dec")).toBeTruthy();
    expect(screen.getByText("10 Dec")).toBeTruthy();
    expect(screen.getByText("2 texts joy couldn't read")).toBeTruthy();
  });

  test("Dismiss posts and removes the text", async () => {
    renderPage(<UnreadTexts />);
    await screen.findByText("Payment of INR 99 to NETFLIX");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss: Payment of INR 99 to NETFLIX" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/unrecognized/dismiss");
    expect(posts[0]!.body).toEqual({ alert_id: "a2" });
    expect(posts[0]!.key).toBeTruthy();
    await waitFor(() => expect(screen.queryByText("Payment of INR 99 to NETFLIX")).toBeNull());
    expect(screen.getByText("1 text joy couldn't read")).toBeTruthy();
  });

  test("with nothing unread, renders nothing", async () => {
    inbox = { count: 0, items: [], by_bank: [] };
    const { container } = renderPage(<UnreadTexts />);
    await act(() => new Promise((r) => setTimeout(r, 20)));
    expect(container.textContent).toBe("");
  });
});
