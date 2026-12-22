import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import { current as toasts, dismiss } from "@/components/ui/toast";
import type { PayeeList } from "@/services/generated";
import { renderPage } from "@/test/page";
import PayeesPage from "./Payees";

const realFetch = globalThis.fetch;

const LIST: PayeeList = {
  total_uncategorized_paise: 320_000,
  covered_paise: 313_000,
  payees: [
    { payee: "SPARSH LEELA RESTAUR", count: 2, paise: 200_000, last_on: "2026-12-06", share_bps: 6250, suggestion: "food", sample: "SPARSH LEELA RESTAUR" },
    { payee: "RAVI KUMAR", count: 2, paise: 110_000, last_on: "2026-12-09", share_bps: 3437, suggestion: "people", sample: "RAVI KUMAR" },
    { payee: "ASHA STORES", count: 1, paise: 3_000, last_on: "2026-12-11", share_bps: 93, suggestion: null, sample: "UPI-ASHA STORES-XXXXXXXXXXXX-UPI" },
  ],
};

const RULES = [
  { pattern: "autopay", category: "donation", max_paise: 20_000 },
  { pattern: "eternal", category: "uncategorized", max_paise: null },
];

type Post = { url: string; body: unknown; key: string | null };
let posts: Post[];

function serve(list: PayeeList = LIST) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(url.endsWith("/recategorize") ? { status: true, recategorized: 4 } : { updated: 2 }), { status: 200 });
    }
    if (url === "/api/ingest/rules") return new Response(JSON.stringify(RULES), { status: 200 });
    if (url.startsWith("/api/ingest/payees")) return new Response(JSON.stringify(list), { status: 200 });
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
});
afterEach(() => {
  for (const n of toasts()) dismiss(n.id);
  cleanup();
  globalThis.fetch = realFetch;
});

describe("Payees joy remembers", () => {
  test("says how each is filed, and changes or forgets one", async () => {
    serve();
    renderPage(<PayeesPage />);
    expect(await screen.findByRole("button", { name: "eternal Ask me each time" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "autopay Donation, up to ₹200" }));
    const form = screen.getByRole("form", { name: "Change autopay" });
    fireEvent.change(within(form).getByLabelText(/Only up to/), { target: { value: "250" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts).toHaveLength(1));
    expect(posts[0]).toMatchObject({ url: "/api/ingest/rules/set", body: { pattern: "autopay", category: "donation", up_to: "250" } });
    fireEvent.click(await screen.findByRole("button", { name: "eternal Ask me each time" }));
    fireEvent.click(screen.getByRole("button", { name: "Forget" }));
    fireEvent.click(screen.getByRole("button", { name: "Tap again to forget" }));
    await waitFor(() => expect(posts).toHaveLength(2));
    expect(posts[1]).toMatchObject({ url: "/api/ingest/rules/forget", body: { pattern: "eternal" } });
  });
});

describe("Sort by payee", () => {
  test("each payee with its rows, money, last day and the server's suggestion picked", async () => {
    serve();
    renderPage(<PayeesPage />);
    expect(await screen.findByRole("heading", { name: "Sort by payee", level: 1 })).toBeTruthy();
    expect(screen.getByText("₹3,200 uncategorised in the last year")).toBeTruthy();
    const ravi = screen.getByRole("listitem", { name: "RAVI KUMAR" });
    expect(within(ravi).getByText("2 payments · last 9 Dec")).toBeTruthy();
    expect(within(ravi).getByText("₹1,100")).toBeTruthy();
    expect((within(ravi).getByRole("combobox", { name: "Category for RAVI KUMAR" }) as HTMLSelectElement).value).toBe("people");
    const asha = screen.getByRole("listitem", { name: "ASHA STORES" });
    expect(within(asha).getByText("1 payment · last 11 Dec")).toBeTruthy();
    // Office travel and transfers are filed a row at a time: never offered here.
    const options = Array.from((within(ravi).getByRole("combobox") as HTMLSelectElement).options).map((o) => o.value);
    expect(options.includes("office_travel") || options.includes("transfer") || options.includes("uncategorized")).toBe(false);
    // No suggestion: nothing is filed until a category is picked.
    expect((within(asha).getByRole("button", { name: "File 1" }) as HTMLButtonElement).disabled).toBe(true);
  });

  test("File all files the payee's rows, remembering it unless told not to", async () => {
    serve();
    renderPage(<PayeesPage />);
    const ravi = await screen.findByRole("listitem", { name: "RAVI KUMAR" });
    expect((within(ravi).getByRole("checkbox", { name: "Remember for next time" }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(within(ravi).getByRole("button", { name: "File 2" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/ingest/payees/categorize");
    expect(posts[0]!.body).toEqual({ payee: "RAVI KUMAR", category: "people", remember: true, days: 365 });
    expect(posts[0]!.key).toBeTruthy();
    await waitFor(() => {
      if (!toasts().some((t) => t.title === "Filed 2 from RAVI KUMAR under People")) throw new Error("no toast yet");
    });
    const asha = screen.getByRole("listitem", { name: "ASHA STORES" });
    fireEvent.change(within(asha).getByRole("combobox", { name: "Category for ASHA STORES" }), { target: { value: "groceries" } });
    fireEvent.click(within(asha).getByRole("checkbox", { name: "Remember for next time" }));
    fireEvent.click(within(asha).getByRole("button", { name: "File 1" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.body).toEqual({ payee: "ASHA STORES", category: "groceries", remember: false, days: 365 });
  });

  test("nothing uncategorised says so", async () => {
    serve({ total_uncategorized_paise: 0, covered_paise: 0, payees: [] });
    renderPage(<PayeesPage />);
    expect(await screen.findByText("Every payment of the last year is filed.")).toBeTruthy();
  });

  test("re-files imported rows and says what changed", async () => {
    serve();
    renderPage(<PayeesPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Re-file imported rows" }));
    expect(await screen.findByText("4 imported rows re-filed.")).toBeTruthy();
    expect(posts[0]!.url).toBe("/api/ingest/recategorize");
  });
});
