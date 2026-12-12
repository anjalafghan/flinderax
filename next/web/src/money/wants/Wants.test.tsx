import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { MoveRow, QuestionView, TakeBackOut, WantsOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import { envelopeB, fakeFetch, wants } from "./testData";
import { Wants } from "./Wants";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

function serve(w: WantsOut = wants, moves: MoveRow[] = [], questions: QuestionView[] = []) {
  const f = fakeFetch({ "/api/wants": w, "/api/moves/list": moves, "/api/money/questions": questions }, () => ({ ...w, say: "Done" }));
  globalThis.fetch = f.fetch;
  return f.posts;
}

const waiting: TakeBackOut = {
  id: "tb1",
  goal_id: "b",
  name: "Want B",
  reason: "take_back",
  amount_paise: 100_000,
  to_spending: true,
  moved_on: null,
  text: "Move ₹1,000 from Kotak to HDFC",
};

const question = (over: Partial<QuestionView>): QuestionView => ({
  txn_id: "debit",
  account_id: "kotak",
  account_name: "Kotak",
  on: "2026-12-10",
  merchant: null,
  amount_paise: 100_000,
  answered_paise: 0,
  free_before_paise: 0,
  took_goal_money_paise: 0,
  draws: [],
  before_answers: [],
  text: "₹1,000 left Kotak on 10 Dec. What was it?",
  parts: [],
  choices: { kinds: ["want", "invested"], want_goals: [{ id: "a", name: "Want A" }, { id: "b", name: "Want B" }], need_goals: [], bills: [], spending_account: "HDFC", split: true },
  ...over,
});

describe("Wants", () => {
  test("the lines are the server's how terms, in order, ending in Personal", async () => {
    serve();
    renderPage(<Wants />);
    const lines = await screen.findByRole("list", { name: "This month's wants" });
    const text = lines.textContent ?? "";
    const at = ["₹28,460", "₹16,000", "₹5,064", "₹1,999", "₹5,397"].map((x) => text.indexOf(x));
    expect(at.every((i) => i >= 0)).toBe(true);
    expect([...at].sort((x, y) => x - y)).toEqual(at);
    expect(within(lines).getByText("Personal")).toBeTruthy();
    // The sum itself, from the same terms.
    expect(screen.getByText("₹28,460 Wants − ₹16,000 Dates − ₹5,064 Want goals − ₹1,999 Wants paid as fixed payments = ₹5,397 Personal")).toBeTruthy();
  });

  test("a skipped need and the ₹0 floor are lines too, so the lines add up", async () => {
    const how = {
      terms: [
        { label: "Wants", paise: 1_000_000 },
        { label: "Dates", paise: -1_600_000 },
        { label: "Skipped goals", paise: 200_000 },
        { label: "Not below ₹0", paise: 400_000 },
      ],
      result_paise: 0,
      result_label: "Personal",
    };
    serve({ ...wants, personal: { paise: 0, how } });
    renderPage(<Wants />);
    const lines = await screen.findByRole("list", { name: "This month's wants" });
    expect(within(lines).getByText("Skipped goals")).toBeTruthy();
    expect(within(lines).getByText("Not below ₹0")).toBeTruthy();
    expect(within(lines).getByText("+₹4,000")).toBeTruthy();
  });

  test("an envelope says its monthly amount and its ready month in the server's word", async () => {
    serve();
    renderPage(<Wants />);
    const b = await screen.findByRole("listitem", { name: "Want B" });
    expect(within(b).getByText("₹2,532 a month · ready in February")).toBeTruthy();
    expect(within(b).getByText("Filling")).toBeTruthy();
    expect(within(b).getByText("₹7,000 of ₹15,192")).toBeTruthy();
  });

  test("Move Want B up posts the new order with an Idempotency-Key", async () => {
    const posts = serve();
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Move Want B up" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/wants/order");
    expect(posts[0]!.body).toEqual({ goal_ids: ["b", "a"] });
    expect(posts[0]!.key).toBeTruthy();
    expect((screen.getByRole("button", { name: "Move Want A up" }) as HTMLButtonElement).disabled).toBe(true);
  });

  test("pause and resume from the envelope's menu", async () => {
    const posts = serve({ ...wants, envelopes: [wants.envelopes[0]!, { ...envelopeB, status: "paused" }] });
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "More for Want A" }));
    fireEvent.click(screen.getByRole("button", { name: "Pause Want A" }));
    fireEvent.click(screen.getByRole("button", { name: "More for Want B" }));
    fireEvent.click(screen.getByRole("button", { name: "Resume Want B" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts.map((p) => [p.url, p.body])).toEqual([
      ["/api/wants/pause", { goal_id: "a" }],
      ["/api/wants/resume", { goal_id: "b" }],
    ]);
  });

  test("a monthly amount goes as typed; the server reads the rupees", async () => {
    const posts = serve();
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "More for Want A" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Want A a month" }), { target: { value: "3,000" } });
    fireEvent.click(screen.getByRole("button", { name: "Save Want A a month" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toMatchObject({ url: "/api/wants/monthly", body: { goal_id: "a", monthly: "3,000" } });
  });

  test("bought, paid from Kotak, names the withdrawal and its own figure", async () => {
    const plan = { accounts: [{ account_id: "hdfc", name: "HDFC", role: "spending" }, { account_id: "kotak", name: "Kotak", role: "reserve" }] };
    const f = fakeFetch({ "/api/wants": wants, "/api/moves/list": [], "/api/money/questions": [question({})], "/api/dashboard/summary": plan }, () => ({ ...wants, say: "Bought" }));
    globalThis.fetch = f.fetch;
    const posts = f.posts;
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "More for Want B" }));
    fireEvent.click(screen.getByRole("button", { name: "Bought Want B" }));
    fireEvent.click(await screen.findByRole("radio", { name: "Kotak" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Which withdrawal" }), { target: { value: "debit" } });
    fireEvent.click(screen.getByRole("button", { name: "Save bought" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toMatchObject({ url: "/api/wants/bought", body: { goal_id: "b", price_paise: 100_000, paid_from: { from: "reserve", txn_id: "debit" } } });
  });

  test("bought from the spending account sends the price as typed", async () => {
    const posts = serve();
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "More for Want B" }));
    fireEvent.click(screen.getByRole("button", { name: "Bought Want B" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Price" }), { target: { value: "6,500" } });
    fireEvent.click(screen.getByRole("button", { name: "Save bought" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toMatchObject({ url: "/api/wants/bought", body: { goal_id: "b", price: "6,500", paid_from: { from: "spending" } } });
  });

  test("a take back waiting to move: I moved it, or Cancel", async () => {
    const posts = serve({ ...wants, take_backs: [waiting] });
    renderPage(<Wants />);
    const row = await screen.findByRole("listitem", { name: "Take back from Want B" });
    expect(within(row).getByText("Move ₹1,000 from Kotak to HDFC")).toBeTruthy();
    fireEvent.click(within(row).getByRole("button", { name: "I moved it" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toMatchObject({ url: "/api/wants/take-back/moved", body: { take_back_id: "tb1" } });
    fireEvent.click(within(row).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!).toMatchObject({ url: "/api/wants/take-back/cancel", body: { take_back_id: "tb1" } });
  });

  test("a moved take back the bank can't show, because its debit was answered otherwise, says so", async () => {
    const moved: TakeBackOut = { ...waiting, moved_on: "2026-12-10", text: "Moved ₹1,000 from Kotak to HDFC on 10 Dec" };
    const tap: MoveRow = {
      move_id: "m1", kind: "take_back", key: "tb1", amount_paise: 100_000, mode: "moved", from_account_id: "kotak", to_account_id: "hdfc",
      created_at: "2026-12-10T05:00:00Z", source: "tap", to_txn_id: null, unseen_paise: 100_000, seen_paise: 0,
    };
    const invested = question({ answered_paise: 100_000, parts: [{ kind: "invested", amount_paise: 100_000, goal_id: null, commitment_id: null }] });
    serve({ ...wants, take_backs: [moved] }, [tap], [invested]);
    renderPage(<Wants />);
    const row = await screen.findByRole("listitem", { name: "Take back from Want B" });
    const note = await within(row).findByText(/disagree/);
    expect(note.textContent).toContain("₹1,000 left Kotak on 10 Dec");
    expect(within(row).getByRole("link", { name: "Fix it in What was it?" }).getAttribute("href")).toBe("#question-debit");
    expect(within(row).queryByRole("button", { name: "I moved it" })).toBeNull();
  });

  test("envelope money is never called spendable", async () => {
    serve();
    renderPage(<Wants />);
    await screen.findByRole("listitem", { name: "Want B" });
    expect(document.body.textContent ?? "").not.toMatch(/spendable|safe to spend/i);
  });
});
