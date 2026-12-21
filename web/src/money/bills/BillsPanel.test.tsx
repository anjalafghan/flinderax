import { afterEach, beforeEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { BillsOverview, Suggestions } from "@/services/generated";
import { renderPage } from "@/test/page";
import { BillsPanel } from "./BillsPanel";

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown }[];

const rent = {
  bill: { date: "2026-11-07", label: "Rent", amount_paise: 1_500_000, kind: "monthly" as const, account_id: null, covered_paise: 0, commitment_id: "rent" },
  left_paise: 1_500_000,
  days_away: 2,
  covered_line: null,
  put_off: null,
};
const perfume = {
  bill: { date: "2026-11-20", label: "Perfume", amount_paise: 400_000, kind: "periodic" as const, account_id: null, covered_paise: 0, commitment_id: "perfume" },
  left_paise: 400_000,
  days_away: 15,
  covered_line: "₹1,000 of ₹4,000 paid",
  put_off: "Not in November",
};
const overview: BillsOverview = {
  due_paise: 1_900_000,
  due_note: "2 bills across 2 weeks",
  week_paise: 1_500_000,
  week_note: "Rent on 7 Nov",
  saving_paise: 400_000,
  saved_paise: 100_000,
  saving_pct: 25,
  saving_note: "1 irregular bill · ₹1,000 set aside",
  weeks: [
    { label: "This week", start: "2026-11-05", left_paise: 1_500_000, bills: [rent] },
    { label: "Week of 19 Nov", start: "2026-11-19", left_paise: 400_000, bills: [perfume] },
  ],
  funds: [{ fund: { label: "Perfume", amount_paise: 400_000, due: "2026-11-20", saved_paise: 100_000 }, pct: 25 }],
};
const suggestions: Suggestions = { spotted: [], dismissed: 0 };

beforeEach(() => {
  posts = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)) });
      return new Response("{}", { status: 200 });
    }
    if (url.startsWith("/api/bills/overview")) return new Response(JSON.stringify(overview), { status: 200 });
    if (url.startsWith("/api/bills/suggestions")) return new Response(JSON.stringify(suggestions), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

test("the tiles are the server's figures and words", async () => {
  renderPage(<BillsPanel />);
  const tiles = await screen.findByRole("region", { name: "Bills summary" });
  const t = within(tiles);
  expect(t.getByText("₹19,000")).toBeTruthy();
  expect(t.getByText("2 bills across 2 weeks")).toBeTruthy();
  expect(t.getByText("₹15,000")).toBeTruthy();
  expect(t.getByText("Rent on 7 Nov")).toBeTruthy();
  expect(t.getByText("₹4,000")).toBeTruthy();
  expect(t.getByText("1 irregular bill · ₹1,000 set aside")).toBeTruthy();
});

test("bills come by week, each week's total from the server", async () => {
  renderPage(<BillsPanel />);
  const week = await screen.findByRole("region", { name: "Week of 19 Nov" });
  expect(within(week).getByText("Perfume")).toBeTruthy();
  expect(within(week).getAllByText("₹4,000").length).toBeGreaterThan(0);
  expect(within(week).getByText("₹1,000 of ₹4,000 paid")).toBeTruthy();
});

test("put off posts the commitment once; only offered where the server says", async () => {
  renderPage(<BillsPanel />);
  const btn = await screen.findByRole("button", { name: "Not in November: put Perfume off a month" });
  expect(screen.getAllByRole("button", { name: /put .* off a month/ }).length).toBe(1);
  fireEvent.click(btn);
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]).toEqual({ url: "/api/plan/commitment/put-off", body: { id: "perfume" } });
});
