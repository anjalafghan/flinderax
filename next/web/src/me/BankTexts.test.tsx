import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { KeyStatus, NewKey } from "@/services/generated";
import { renderPage } from "@/test/page";
import { BankTexts } from "./BankTexts";

const realFetch = globalThis.fetch;
const iso = (msAgo: number) => new Date(Date.now() - msAgo).toISOString().replace(/\.\d+Z$/, "Z");

// Not a real key: a made-up value of the right shape.
const KEY = "fx_TEST0000000000000000000000000000000000000";
const made: NewKey = { key: KEY };

type Post = { url: string; key: string | null };
let posts: Post[];
let copied: string[];

/** `"lost"`: the POST reached the server but its answer never came back (a TypeError). */
function serve(status: KeyStatus, reply: { status: number; body: unknown } | "lost" = { status: 200, body: made }) {
  let current = status;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, key: new Headers(init.headers).get("Idempotency-Key") });
      if (reply === "lost") throw new TypeError("Load failed");
      if (reply.status < 300) current = { has_key: true, created_at: iso(0), last_used_at: null };
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }
    if (url === "/api/ingest/key/status") return new Response(JSON.stringify(current), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
  copied = [];
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: async (t: string) => void copied.push(t) },
  });
  localStorage.clear();
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const used: KeyStatus = { has_key: true, created_at: iso(5 * 86_400_000), last_used_at: iso(3 * 3_600_000) };

describe("Bank texts", () => {
  test("says when the last text came", async () => {
    serve(used);
    renderPage(<BankTexts />);
    expect(await screen.findByRole("heading", { name: "Bank texts" })).toBeTruthy();
    expect(await screen.findByText("Last text 3 h ago")).toBeTruthy();
  });

  test("No text yet when none has come", async () => {
    serve({ has_key: false, created_at: null, last_used_at: null });
    renderPage(<BankTexts />);
    expect(await screen.findByText("No text yet")).toBeTruthy();
  });

  test("Make a new key asks first; going back sends nothing", async () => {
    serve(used);
    renderPage(<BankTexts />);
    fireEvent.click(await screen.findByRole("button", { name: "Make a new key" }));
    expect(screen.getByText("The iPhone shortcut stops working until you paste the new key into it.")).toBeTruthy();
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Keep the old key" }));
    expect(screen.queryByText(/stops working/)).toBeNull();
    expect(posts.length).toBe(0);
  });

  test("once confirmed it posts with a key and shows the new key once", async () => {
    serve(used);
    renderPage(<BankTexts />);
    fireEvent.click(await screen.findByRole("button", { name: "Make a new key" }));
    fireEvent.click(screen.getByRole("button", { name: "Yes, make a new key" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/key/rotate");
    expect(posts[0]!.key).toBeTruthy();
    expect(await screen.findByText("Copy this key now: it is shown only once.")).toBeTruthy();
    expect(screen.getByText(KEY)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await waitFor(() => expect(copied).toEqual([KEY]));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByText("No text yet")).toBeTruthy();
    expect(document.body.innerHTML).not.toContain(KEY);
    expect(JSON.stringify({ ...localStorage })).not.toContain(KEY);
  });

  test("a refusal shows the server's words", async () => {
    serve(used, { status: 500, body: { error: "Something went wrong." } });
    renderPage(<BankTexts />);
    fireEvent.click(await screen.findByRole("button", { name: "Make a new key" }));
    fireEvent.click(screen.getByRole("button", { name: "Yes, make a new key" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.queryByText(/shown only once/)).toBeNull();
  });

  // A lost answer is not sent again: the retry would only meet the first one's 409 (the key is
  // never replayed), so the person is told what may have happened instead.
  test("a lost answer is not retried and says the key may have changed", async () => {
    serve(used, "lost");
    renderPage(<BankTexts />);
    fireEvent.click(await screen.findByRole("button", { name: "Make a new key" }));
    fireEvent.click(screen.getByRole("button", { name: "Yes, make a new key" }));
    expect(await screen.findByText("It may have worked. If you didn't see a new key, make another: the old one may have stopped working.")).toBeTruthy();
    expect(posts.length).toBe(1);
  });
});
