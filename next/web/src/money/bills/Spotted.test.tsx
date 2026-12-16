import { afterEach, beforeEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { Suggestions } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Spotted } from "./Spotted";

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown; key: string | null }[];
let answer: Suggestions;

const netflix = {
  merchant: "netflix com",
  label: "NETFLIX.COM",
  every: "monthly" as const,
  amount_paise: 64_900,
  day: 4,
  month: null,
  last_on: "2026-10-04",
  times: 3,
  was_paise: null,
  note: "₹649 every month, seen 3 times",
  category: "entertainment",
  card_id: null,
  by_hand: null,
};

beforeEach(() => {
  posts = [];
  answer = { spotted: [netflix], dismissed: 2 };
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") {
      posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response("{}", { status: 200 });
    }
    return new Response(JSON.stringify(answer), { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

test("shows what the server spotted, in its own words, with the count", async () => {
  renderPage(<Spotted />);
  expect(await screen.findByText("NETFLIX.COM")).toBeTruthy();
  expect(screen.getByText("₹649 every month, seen 3 times")).toBeTruthy();
  expect(screen.getByText("1 spotted")).toBeTruthy();
});

test("add posts only the merchant, once, with an Idempotency-Key", async () => {
  renderPage(<Spotted />);
  fireEvent.click(await screen.findByRole("button", { name: "Add NETFLIX.COM as a fixed payment" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.url).toBe("/api/bills/suggestions/add");
  expect(posts[0]!.body).toEqual({ merchant: "netflix com" });
  expect(posts[0]!.key).toBeTruthy();
});

test("not a subscription dismisses it; bring back restores the dismissed ones", async () => {
  renderPage(<Spotted />);
  fireEvent.click(await screen.findByRole("button", { name: "NETFLIX.COM is not a subscription" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!).toMatchObject({ url: "/api/bills/suggestions/dismiss", body: { merchant: "netflix com" } });
  fireEvent.click(screen.getByRole("button", { name: "Bring back 2 dismissed" }));
  await waitFor(() => expect(posts.length).toBe(2));
  expect(posts[1]!.url).toBe("/api/bills/suggestions/restore");
});

test("nothing spotted and nothing dismissed: the card says so, with no restore", async () => {
  answer = { spotted: [], dismissed: 0 };
  renderPage(<Spotted />);
  expect(await screen.findByText("Nothing new spotted.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Bring back/ })).toBeNull();
});

test("one that must be added by hand says why and offers no Add", async () => {
  answer = { spotted: [{ ...netflix, card_id: null, by_hand: "Charged to a card once a year: add it by hand under Fixed payments" }], dismissed: 0 };
  renderPage(<Spotted />);
  expect(await screen.findByText("Charged to a card once a year: add it by hand under Fixed payments")).toBeTruthy();
  expect(screen.queryByRole("button", { name: /as a fixed payment/ })).toBeNull();
  expect(screen.getByRole("button", { name: "NETFLIX.COM is not a subscription" })).toBeTruthy();
});
