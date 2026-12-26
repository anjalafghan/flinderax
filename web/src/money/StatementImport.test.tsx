import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { StatementResult } from "@/services/generated";
import { renderPage } from "@/test/page";
import { StatementImport } from "./StatementImport";

const realFetch = globalThis.fetch;

const result: StatementResult = {
  total: 6,
  added: 3,
  duplicates: 1,
  matched_alerts: 2,
  upgraded: 2,
  linked: 0,
  skipped: 0,
  uncategorized: 1,
  categorized: 4,
  first_date: "2026-12-01",
  last_date: "2026-12-10",
  balance_updated: null,
  balance_kept: null,
  older_recategorized: 0,
  chain_ok: true,
  opening_paise: null,
  closing_paise: null,
  not_on_statement: 0,
  holder_name_suggestion: null,
  card_bill: null,
  notes_added: 4,
  filed_by_note: 2,
};

type Post = { url: string; body: FormData; key: string | null; contentType: string | null };
let posts: Post[];

function serve(reply: { status: number; body: unknown } = { status: 200, body: result }) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      const headers = new Headers(init.headers);
      posts.push({ url, body: init.body as FormData, key: headers.get("Idempotency-Key"), contentType: headers.get("Content-Type") });
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }
    if (url.startsWith("/api/accounts"))
      return new Response(JSON.stringify([{ account_id: "acc1", name: "Example Bank" }, { account_id: "acc2", name: "Example Savings" }]), { status: 200 });
    if (url.startsWith("/api/card/get_all_cards"))
      return new Response(JSON.stringify({ cards: [{ card_id: "card1", card_name: "Example Card" }] }), { status: 200 });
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

const file = () => new File(["Date,Narration\n"], "statement.txt", { type: "text/plain" });

async function choose(f: File) {
  const input = (await screen.findByLabelText("Statement file")) as HTMLInputElement;
  fireEvent.change(input, { target: { files: [f] } });
}

describe("Import a statement", () => {
  test("sends the file and the account as a form, with an Idempotency-Key, and says what it did", async () => {
    serve();
    renderPage(<StatementImport />);
    expect(await screen.findByRole("heading", { name: "Import a statement" })).toBeTruthy();
    await screen.findByRole("option", { name: "Example Bank" });
    await choose(file());
    fireEvent.click(screen.getByRole("button", { name: "Import" }));
    await waitFor(() => expect(posts.length).toBe(1));
    const p = posts[0]!;
    expect(p.url).toBe("/api/ingest/statement/upload");
    expect(p.body).toBeInstanceOf(FormData);
    expect((p.body.get("file") as File).name).toBe("statement.txt");
    expect(p.body.get("account_id")).toBe("acc1");
    expect(p.body.get("card_id")).toBeNull();
    expect(p.key).toBeTruthy();
    // The browser sets the multipart boundary itself.
    expect(p.contentType).toBeNull();
    expect(await screen.findByText("3 new, 2 matched to bank texts, 1 already here")).toBeTruthy();
    expect(screen.getByText("4 notes added, 2 filed as Dates by their note")).toBeTruthy();
  });

  test("a card statement names the card", async () => {
    serve();
    renderPage(<StatementImport />);
    await screen.findByRole("option", { name: "Example Card" });
    fireEvent.change(screen.getByRole("combobox", { name: "Statement for" }), { target: { value: "card:card1" } });
    await choose(file());
    fireEvent.click(screen.getByRole("button", { name: "Import" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body.get("card_id")).toBe("card1");
    expect(posts[0]!.body.get("account_id")).toBeNull();
  });

  test("no file, no import", async () => {
    serve();
    renderPage(<StatementImport />);
    await screen.findByRole("option", { name: "Example Bank" });
    expect((screen.getByRole("button", { name: "Import" }) as HTMLButtonElement).disabled).toBe(true);
  });

  test("a refusal shows the server's message", async () => {
    serve({ status: 400, body: { message: "This is the Excel export. Download the Delimited (.txt) format instead." } });
    renderPage(<StatementImport />);
    await screen.findByRole("option", { name: "Example Bank" });
    await choose(file());
    fireEvent.click(screen.getByRole("button", { name: "Import" }));
    expect(await screen.findByText("This is the Excel export. Download the Delimited (.txt) format instead.")).toBeTruthy();
  });

  test("a file joy can't read offers the column picker, then resends with the mapping and layout", async () => {
    const preview = {
      preview: { header_row: 0, rows: [["Posted", "Details", "Out", "In"], ["01/12/2026", "TEA", "50.00", ""]], guessed: null },
      signature: "sig",
      known_profile: false,
    };
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (init?.method === "POST") {
        posts.push({ url, body: init.body as FormData, key: null, contentType: null });
        if (url.endsWith("/statement/preview")) return new Response(JSON.stringify(preview), { status: 200 });
        const mapped = (init.body as FormData).get("mapping") !== null;
        return mapped
          ? new Response(JSON.stringify(result), { status: 200 })
          : new Response(JSON.stringify({ error: "needs_mapping", preview: {} }), { status: 422 });
      }
      if (url.startsWith("/api/accounts")) return new Response(JSON.stringify([{ account_id: "acc1", name: "Example Bank" }]), { status: 200 });
      return new Response(JSON.stringify({ cards: [] }), { status: 200 });
    }) as unknown as typeof fetch;
    renderPage(<StatementImport />);
    await screen.findByRole("option", { name: "Example Bank" });
    await choose(file());
    fireEvent.click(screen.getByRole("button", { name: "Import" }));
    fireEvent.click(await screen.findByRole("button", { name: "Choose the columns" }));
    await screen.findByRole("group", { name: "Choose the columns" });
    expect(posts.at(-1)!.url).toBe("/api/ingest/statement/preview");
    const import_ = () => screen.getByRole("button", { name: "Import with these columns" }) as HTMLButtonElement;
    expect(import_().disabled).toBe(true);
    fireEvent.change(screen.getByRole("combobox", { name: "Date column" }), { target: { value: "0" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Narration column" }), { target: { value: "1" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Paid column" }), { target: { value: "2" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Received column" }), { target: { value: "3" } });
    fireEvent.change(screen.getByPlaceholderText("Statement layout"), { target: { value: "My bank" } });
    fireEvent.click(import_());
    await waitFor(() => expect(posts.length).toBe(3));
    const body = posts[2]!.body;
    expect(posts[2]!.url).toBe("/api/ingest/statement/upload");
    expect(JSON.parse(String(body.get("mapping")))).toEqual({
      header_row: 0,
      date: 0,
      narration: 1,
      debit: 2,
      credit: 3,
      amount: null,
      sign: { kind: "separate_columns" },
      balance: null,
      reference: null,
      date_order: "dmy",
    });
    expect(body.get("save_profile")).toBe("true");
    expect(body.get("label")).toBe("My bank");
    expect(await screen.findByText("3 new, 2 matched to bank texts, 1 already here")).toBeTruthy();
  });
});
