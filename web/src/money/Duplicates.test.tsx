import { afterEach, beforeEach, expect, test } from "bun:test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { MemoryRouter } from "react-router-dom";

import type { DuplicatePair } from "@/services/generated";
import { Emis } from "./cards/Emis";
import { ToReview } from "./ToReview";

const realFetch = globalThis.fetch;
type Post = { url: string; body: unknown; anyway: string | null; key: string | null };
let posts: Post[];
let pairs: DuplicatePair[];

const TWICE = "This looks like the fixed payment “AC EMI”, ₹3,815, which is already here. Adding both would count it twice.";
const rent: DuplicatePair = {
  key: "a|b",
  kind: "payment",
  text: "“Rent” is here twice",
  sides: [
    { name: "Rent", detail: "Fixed payment, ₹20,000", to: "/money/fixed" },
    { name: "RENT", detail: "Fixed payment, ₹5,000", to: "/money/fixed" },
  ],
  remove: null,
};
const bank: DuplicatePair = {
  key: "c|d",
  kind: "transaction",
  text: "₹560 looks recorded twice",
  sides: [
    { name: "NADEEM", detail: "₹560 on 1 Sep, Kotak, from the bank", to: "/money/transactions" },
    { name: "NADEEM", detail: "₹560 on 2 Sep, Kotak, from the bank", to: "/money/transactions" },
  ],
  remove: "Remove the one on 2 Sep",
};

beforeEach(() => {
  posts = [];
  pairs = [rent, bank];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method !== "POST") return new Response(JSON.stringify(url === "/api/money/duplicates" ? pairs : url === "/api/money/questions" || url === "/api/dates/pending-happened" ? [] : {}));
    const h = new Headers(init.headers);
    const body = JSON.parse(String(init.body));
    posts.push({ url, body, anyway: h.get("X-Add-Anyway"), key: h.get("Idempotency-Key") });
    if (url === "/api/card/emi/create" && !h.get("X-Add-Anyway")) return new Response(JSON.stringify({ code: "duplicate", field: "label", message: TWICE }), { status: 422 });
    if (url === "/api/money/duplicates/answer") pairs = pairs.filter((p) => p.key !== body.key);
    return new Response(JSON.stringify(pairs));
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const show = (ui: ReactNode) =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter>{ui}</MemoryRouter>
    </QueryClientProvider>,
  );

test("nothing entered twice shows nothing", async () => {
  pairs = [];
  const { container } = show(<ToReview plan={{ money_in: [] }} />);
  await new Promise((r) => setTimeout(r, 20));
  expect(container).toBeEmptyDOMElement();
});

test("one pair at a time: both are real, or the extra bank row goes on a second tap", async () => {
  show(<ToReview plan={{ money_in: [] }} />);
  const first = await screen.findByRole("article", { name: rent.text });
  expect(screen.getAllByRole("article")).toHaveLength(1);
  // Something typed in is changed on its own page: no remove button here.
  expect(within(first).queryByRole("button", { name: /Remove/ })).toBeNull();
  expect(within(first).getAllByRole("link")[0]).toHaveAttribute("href", "/money/fixed");
  fireEvent.click(within(first).getByRole("button", { name: "Both are real" }));
  const second = await screen.findByRole("article", { name: bank.text });
  fireEvent.click(within(second).getByRole("button", { name: "Remove the one on 2 Sep" }));
  expect(posts).toHaveLength(1);
  fireEvent.click(within(second).getByRole("button", { name: "Tap again to remove it" }));
  await waitFor(() => expect(screen.queryByRole("article")).toBeNull());
  expect(posts.map((p) => p.body)).toEqual([
    { key: "a|b", choice: "both_real" },
    { key: "c|d", choice: "remove" },
  ]);
});

test("a save refused as entered twice says why once, and is saved only when both are real", async () => {
  show(<Emis cardId="c1" emis={[]} />);
  fireEvent.click(screen.getByRole("button", { name: "Add an EMI" }));
  for (const [field, value] of [["Name", "AC"], ["Each month (₹)", "3815"], ["Still owed (₹)", "11000"], ["Months left", "3"]] as const) fireEvent.change(screen.getByLabelText(field), { target: { value } });
  expect(screen.queryByRole("button", { name: "Both are real, save" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Add EMI" }));
  expect(await screen.findAllByText(TWICE)).toHaveLength(1);
  // Changing the entry takes the offer away: it was about what was typed before.
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "AC 2" } });
  await waitFor(() => expect(screen.queryByRole("button", { name: "Both are real, save" })).toBeNull());
  fireEvent.click(screen.getByRole("button", { name: "Add EMI" }));
  fireEvent.click(await screen.findByRole("button", { name: "Both are real, save" }));
  // Saved: the form closes.
  await screen.findByRole("button", { name: "Add an EMI" });
  expect(posts.map((p) => p.anyway)).toEqual([null, null, "1"]);
  expect(posts[2]!.body).toEqual(posts[1]!.body);
  expect(posts[2]!.key).not.toBe(posts[1]!.key);
});
