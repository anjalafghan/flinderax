import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { renderPage } from "@/test/page";
import { Calendar } from "./Calendar";

const realFetch = globalThis.fetch;
const OLD = "https://joy.example/api/public/reminders/aaaa.ics";
const NEW = "https://joy.example/api/public/reminders/bbbb.ics";
let posts: { url: string; key: string | null }[];
let copied: string[];

beforeEach(() => {
  posts = [];
  copied = [];
  let current = OLD;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, key: new Headers(init.headers).get("Idempotency-Key") });
      current = NEW;
      return new Response(JSON.stringify({ url: NEW }), { status: 200 });
    }
    if (url === "/api/reminders/link") return new Response(JSON.stringify({ url: current }), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as typeof fetch;
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (t: string) => void copied.push(t) } });
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("Calendar", () => {
  test("copies the link and says what the calendar shows", async () => {
    renderPage(<Calendar />);
    fireEvent.click(await screen.findByRole("button", { name: "Copy the calendar link" }));
    await waitFor(() => expect(copied).toEqual([OLD]));
    expect(await screen.findByText("Copied")).toBeTruthy();
    expect(screen.getByText(/people's dates \(without names\), card bills and the weekly check/)).toBeTruthy();
  });

  test("a new link asks first, then replaces the old one", async () => {
    renderPage(<Calendar />);
    fireEvent.click(await screen.findByRole("button", { name: "Make a new calendar link" }));
    expect(screen.getByText(/The old link stops working/)).toBeTruthy();
    expect(posts).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Yes, make a new link" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/reminders/link/reset");
    expect(posts[0]!.key).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: "Copy the calendar link" }));
    await waitFor(() => expect(copied).toEqual([NEW]));
  });
});
