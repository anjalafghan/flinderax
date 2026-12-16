import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { PendingRow } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Pending } from "./Pending";

const realFetch = globalThis.fetch;
type Post = { url: string; body: unknown; key: string | null };
let posts: Post[];

beforeEach(() => {
  posts = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    posts.push({ url: String(input), body: JSON.parse(String(init?.body ?? "{}")), key: new Headers(init?.headers).get("Idempotency-Key") });
    return new Response(JSON.stringify({ id: "p9", status: true }), { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const CHARGES: PendingRow[] = [
  { charge_id: "p1", label: "Hotel hold", amount_paise: 250_050, stale: false },
  { charge_id: "p2", label: "Old order", amount_paise: 25_000, stale: true },
];

describe("Charges not billed yet", () => {
  test("lists each with its amount, says which are left out, and clears one", async () => {
    renderPage(<Pending cardId="c1" charges={CHARGES} stalePaise={25_000} />);
    const list = screen.getByRole("list", { name: "Charges not billed yet" });
    const hotel = within(list).getByRole("listitem", { name: "Hotel hold" });
    expect(within(hotel).getByText("₹2,500.50")).toBeTruthy();
    expect(within(within(list).getByRole("listitem", { name: "Old order" })).getByText("Older than a month: not counted")).toBeTruthy();
    expect(screen.getByText("₹250 is older than a month and left out of the next bill. Clear what has posted.")).toBeTruthy();
    fireEvent.click(within(hotel).getByRole("button", { name: "Clear" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/card/pending/clear");
    expect(posts[0]!.body).toEqual({ charge_id: "p1" });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("adds one: what it was and the amount as typed", async () => {
    renderPage(<Pending cardId="c1" charges={[]} stalePaise={0} />);
    expect(screen.getByText("Nothing waiting to be billed.")).toBeTruthy();
    const form = screen.getByRole("form", { name: "Add a charge not billed yet" });
    expect((within(form).getByRole("button", { name: "Add" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(within(form).getByRole("textbox", { name: "What it was" }), { target: { value: "Flight" } });
    fireEvent.change(within(form).getByRole("textbox", { name: "Amount (₹)" }), { target: { value: "12,400" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/card/pending/create");
    expect(posts[0]!.body).toEqual({ card_id: "c1", label: "Flight", amount: "12,400" });
    await waitFor(() => expect((within(form).getByRole("textbox", { name: "What it was" }) as HTMLInputElement).value).toBe(""));
  });
});
