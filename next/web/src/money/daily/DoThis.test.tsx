import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { current, dismiss } from "@/components/ui/toast";
import { Toaster } from "@/components/ui/toaster";
import type { Action, LedgerAction } from "@/services/generated";
import { renderPage } from "@/test/page";
import { DoThis } from "./DoThis";

const realFetch = globalThis.fetch;
type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];
/** What the next POST does: answer, never answer, or fail with no signal (a lost connection). */
let next: "ok" | "hang" | "fail";
/** The POST (1-based) that fails, whatever `next` says. */
let failOn: number | null;

beforeEach(() => {
  // Toasts live in a module-level store: one test's must not answer the next one's "Undo".
  for (const t of current()) dismiss(t.id);
  posts = [];
  next = "ok";
  failOn = null;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") {
      posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      if (next === "hang") return new Promise<Response>(() => {});
      if (next === "fail" || failOn === posts.length) return new Response(JSON.stringify({ error: "Try again" }), { status: 500 });
      return new Response(JSON.stringify({ move_id: `m${posts.length}`, status: true }), { status: 200 });
    }
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const ledger: LedgerAction = {
  kind: "allocation",
  key: "2026-12-01",
  amount_paise: 2_000_000,
  from_account_id: "hdfc",
  to_account_id: "kotak",
  skippable_paise: 0,
  parts: [],
};
const saveAction: Action = { text: "Move ₹20,000 from HDFC to Kotak", severity: "warn", ledger };
const info: Action = { text: "Your card bill is paid", severity: "info", ledger: null };

const plan = (actions: Action[]) => ({ actions });

describe("DoThis", () => {
  test("shows each action's text", () => {
    renderPage(<DoThis plan={plan([saveAction, info])} />);
    expect(screen.getByText("Move ₹20,000 from HDFC to Kotak")).toBeTruthy();
    expect(screen.getByText("Your card bill is paid")).toBeTruthy();
    expect(screen.getByText("2 things")).toBeTruthy();
  });

  test("with nothing to do, renders nothing", () => {
    const { container } = renderPage(<DoThis plan={plan([])} />);
    expect(container.textContent).toBe("");
  });

  test("I moved ₹X records the action's exact move", async () => {
    renderPage(<DoThis plan={plan([saveAction])} />);
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹20,000" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/moves/record");
    expect(posts[0]!.body).toEqual({
      kind: "allocation",
      key: "2026-12-01",
      amount_paise: 2_000_000,
      mode: "moved",
      from_account_id: "hdfc",
      to_account_id: "kotak",
    });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("a card line with parts records each part under its own key", async () => {
    const card: LedgerAction = {
      ...ledger,
      kind: "card_bill",
      key: "c1:2026-12-20",
      amount_paise: 500_000,
      parts: [
        { key: "c1:2026-12-20", amount_paise: 300_000 },
        { key: "c1:2027-01-20", amount_paise: 200_000 },
      ],
    };
    renderPage(<DoThis plan={plan([{ text: "Pay the card", severity: "urgent", ledger: card }])} />);
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹5,000" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts.map((p) => [p.body.key, p.body.amount_paise])).toEqual([
      ["c1:2026-12-20", 300_000],
      ["c1:2027-01-20", 200_000],
    ]);
    expect(posts[0]!.key).not.toBe(posts[1]!.key);
  });

  test("a card line opens its bill: the EMI part held and the card spending to move", async () => {
    const card: LedgerAction = { ...ledger, kind: "card_bill", key: "main:2026-12-13", amount_paise: 618_500 };
    const realPost = globalThis.fetch;
    const asked: unknown[] = [];
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      if (String(input).startsWith("/api/card/breakdown")) {
        asked.push(JSON.parse(String(init?.body)));
        const split = { total_due_paise: 1_000_000, emi_paise: 381_500, card_spending_paise: 618_500, already_moved_paise: 0, to_move_paise: 618_500, due_date: "2026-12-13" };
        return new Response(JSON.stringify({ card_id: "main", name: "Main Card", pay_from_account_id: "kotak", bill_split: split }), { status: 200 });
      }
      if (String(input).startsWith("/api/accounts")) return new Response(JSON.stringify([{ account_id: "kotak", name: "Kotak", kind: "bank" }]), { status: 200 });
      return realPost(input, init);
    }) as unknown as typeof fetch;
    renderPage(<DoThis plan={plan([{ text: "Move ₹6,185 HDFC → Kotak for Main Card's current bill", severity: "urgent", ledger: card }])} />);
    fireEvent.click(screen.getByRole("button", { name: "See the bill" }));
    expect(await screen.findByText("Card spending, to move")).toBeTruthy();
    expect(await screen.findByText("EMI part, already in Kotak")).toBeTruthy();
    expect(asked).toEqual([{ card_id: "main" }]);
    expect(posts).toEqual([]);
  });

  test("the toast's Undo posts moves/undo for the move made", async () => {
    renderPage(
      <>
        <Toaster />
        <DoThis plan={plan([saveAction])} />
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹20,000" }));
    const undo = await screen.findByRole("button", { name: "Undo" });
    fireEvent.click(undo);
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.url).toBe("/api/moves/undo");
    expect(posts[1]!.body).toEqual({ move_id: "m1" });
    expect(posts[1]!.key).toBeTruthy();
  });

  test("Skip this month shows only when part can be skipped", async () => {
    const { unmount } = renderPage(<DoThis plan={plan([saveAction])} />);
    expect(screen.queryByRole("button", { name: /Skip .* this month/ })).toBeNull();
    unmount();
    renderPage(<DoThis plan={plan([{ ...saveAction, ledger: { ...ledger, skippable_paise: 500_000 } }])} />);
    fireEvent.click(screen.getByRole("button", { name: "Skip ₹5,000 this month" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ mode: "skipped", amount_paise: 500_000 });
  });

  test("a take back's I moved goes to the wants' route", async () => {
    const tb: LedgerAction = { ...ledger, kind: "take_back", key: "tb1", from_account_id: "kotak", to_account_id: "hdfc" };
    renderPage(<DoThis plan={plan([{ text: "Move ₹20,000 back", severity: "info", ledger: tb }])} />);
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹20,000" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/wants/take-back/moved");
    expect(posts[0]!.body).toEqual({ take_back_id: "tb1" });
  });

  test("I moved twice sends one key", async () => {
    next = "hang";
    renderPage(<DoThis plan={plan([saveAction])} />);
    const button = screen.getByRole("button", { name: "I moved ₹20,000" });
    fireEvent.click(button);
    fireEvent.click(button);
    await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(true));
    fireEvent.click(button);
    expect(posts.length).toBe(1);
  });

  test("a tap again after a failure reuses the same key", async () => {
    next = "fail";
    renderPage(<DoThis plan={plan([saveAction])} />);
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹20,000" }));
    await screen.findByRole("alert");
    next = "ok";
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹20,000" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.key).toBe(posts[0]!.key);
  });
  test("Already done records the amount and the skippable part as two moves, both undone", async () => {
    renderPage(
      <>
        <Toaster />
        <DoThis plan={plan([{ ...saveAction, ledger: { ...ledger, skippable_paise: 500_000 } }])} />
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Already done" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts.map((p) => [p.url, p.body.mode, p.body.key, p.body.amount_paise])).toEqual([
      ["/api/moves/record", "already_covered", "2026-12-01", 2_000_000],
      ["/api/moves/record", "already_covered", "2026-12-01", 500_000],
    ]);
    expect(posts[0]!.key).not.toBe(posts[1]!.key);
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(posts.length).toBe(4));
    expect(posts.slice(2).map((p) => [p.url, p.body.move_id])).toEqual([
      ["/api/moves/undo", "m2"],
      ["/api/moves/undo", "m1"],
    ]);
  });

  test("Already done with nothing skippable records one move", async () => {
    renderPage(<DoThis plan={plan([saveAction])} />);
    fireEvent.click(screen.getByRole("button", { name: "Already done" }));
    await waitFor(() => expect(posts.length).toBe(1));
    await act(() => new Promise((r) => setTimeout(r, 20)));
    expect(posts.length).toBe(1);
    expect(posts[0]!.body).toMatchObject({ mode: "already_covered", amount_paise: 2_000_000 });
  });

  test("a tap that fails partway offers Undo for the part that landed", async () => {
    failOn = 2;
    const card: LedgerAction = {
      ...ledger,
      kind: "card_bill",
      key: "c1:2026-12-20",
      amount_paise: 500_000,
      parts: [
        { key: "c1:2026-12-20", amount_paise: 300_000 },
        { key: "c1:2027-01-20", amount_paise: 200_000 },
      ],
    };
    renderPage(
      <>
        <Toaster />
        <DoThis plan={plan([{ text: "Pay the card", severity: "urgent", ledger: card }])} />
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹5,000" }));
    const undo = await screen.findByRole("button", { name: "Undo" });
    // The failure is said once: in the toast, not again under the buttons.
    expect(screen.getAllByText(/Only part was recorded/).length).toBe(1);
    fireEvent.click(undo);
    await waitFor(() => expect(posts.length).toBe(3));
    expect(posts[2]!.url).toBe("/api/moves/undo");
    expect(posts[2]!.body).toEqual({ move_id: "m1" });
  });

  test("Undo after a partial tap, then a retry, records new moves under a new key", async () => {
    failOn = 2;
    const card: LedgerAction = {
      ...ledger,
      kind: "card_bill",
      key: "c1:2026-12-20",
      amount_paise: 500_000,
      parts: [
        { key: "c1:2026-12-20", amount_paise: 300_000 },
        { key: "c1:2027-01-20", amount_paise: 200_000 },
      ],
    };
    renderPage(
      <>
        <Toaster />
        <DoThis plan={plan([{ text: "Pay the card", severity: "urgent", ledger: card }])} />
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: "I moved ₹5,000" }));
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(posts.length).toBe(3));
    const button = screen.getByRole("button", { name: "I moved ₹5,000" }) as HTMLButtonElement;
    await waitFor(() => expect(button.disabled).toBe(false));
    fireEvent.click(button);
    await waitFor(() => expect(posts.length).toBe(5));
    const [first, , , again, rest] = posts as [Post, Post, Post, Post, Post];
    expect([again.url, again.body.key, rest.body.key]).toEqual(["/api/moves/record", "c1:2026-12-20", "c1:2027-01-20"]);
    // A new key: the server records the undone part again instead of replaying it.
    expect(again.key).not.toBe(first.key);
  });
});
