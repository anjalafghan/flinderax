import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { MoveRow, QuestionView, TakeBackOut, WantsOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import { envelopeA, envelopeB, fakeFetch, wants } from "./testData";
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
  can_move: true,
  moved_on: null,
  text: "Move ₹1,000 from Kotak to HDFC",
  blocked: null,
};

const question = (over: Partial<QuestionView>): QuestionView => ({
  txn_id: "debit",
  account_id: "kotak",
  account_name: "Kotak",
  on: "2026-12-10",
  merchant: null,
  amount_paise: 100_000,
  answered_paise: 0,
  due_paise: 100_000,
  free_before_paise: 0,
  took_goal_money_paise: 0,
  draws: [],
  before_answers: [],
  text: "₹1,000 left Kotak on 10 Dec. What was it?",
  parts: [],
  reopened: false,
  category: "uncategorized",
  // The picker offers both envelopes as a want (what "Bought it" from Kotak looks for).
  picker: [
    {
      pot: "goal",
      label: "A goal",
      finish: "list",
      in_split: true,
      write: null,
      options: (["a", "b"] as const).map((id) => ({
        value: `want:${id}`,
        label: id === "a" ? "Want A" : "Want B",
        write: { route: "answer" as const, body: { txn_id: "debit", parts: [{ kind: "want" as const, amount_paise: 100_000, goal_id: id, commitment_id: null }] } },
      })),
    },
  ],
  guess: "savings",
  start: [],
  said: [],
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
    // M1: the lines are the sum; it is not written out again below them.
    expect(screen.queryByText(/= ₹5,397 Personal/)).toBeNull();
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

  test("a paused envelope's line is the server's, word for word", async () => {
    // M2: the web writes no line of its own; a paused one names when it starts again.
    const line = "Paused this month · ₹2,532 a month from January · ready in April";
    serve({ ...wants, envelopes: [envelopeA, { ...envelopeB, status: "paused", monthly_paise: 0, line }] });
    renderPage(<Wants />);
    const b = await screen.findByRole("listitem", { name: "Want B" });
    expect(within(b).getByText(line)).toBeTruthy();
  });

  test("an underfunded envelope shows the cash behind it", async () => {
    const line = "₹6,582.84 more is promised to it but isn't in the bank yet";
    serve({ ...wants, envelopes: [{ ...envelopeB, funded_paise: 41_716, line }] });
    renderPage(<Wants />);
    const row = await screen.findByRole("listitem", { name: "Want B" });
    expect(within(row).getByText("₹417.16 of ₹15,192")).toBeTruthy();
    expect(within(row).getByText(line)).toBeTruthy();
  });

  test("only the grip drags an envelope", async () => {
    // M4: text in the card can be selected; the handle is what moves it.
    serve();
    renderPage(<Wants />);
    const b = await screen.findByRole("listitem", { name: "Want B" });
    expect(b.getAttribute("draggable")).toBeNull();
    const grip = within(b).getByLabelText("Drag Want B");
    expect(grip.getAttribute("draggable")).toBe("true");
  });

  test("Move Want B up posts the new order with an Idempotency-Key", async () => {
    const posts = serve();
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want B" }));
    fireEvent.click(screen.getByRole("button", { name: "Move Want B up" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/wants/order");
    expect(posts[0]!.body).toEqual({ goal_ids: ["b", "a"] });
    expect(posts[0]!.key).toBeTruthy();
    // The sheet stays open for the next move.
    expect(screen.getByRole("dialog")).toBeTruthy();
    cleanup();
    serve();
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want A" }));
    expect((screen.getByRole("button", { name: "Move Want A up" }) as HTMLButtonElement).disabled).toBe(true);
  });

  test("pause and resume from the envelope's menu", async () => {
    const posts = serve({ ...wants, envelopes: [wants.envelopes[0]!, { ...envelopeB, status: "paused" }] });
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want A" }));
    fireEvent.click(screen.getByRole("button", { name: "Pause Want A" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Edit want Want B" }));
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
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want A" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Want A a month" }), { target: { value: "3,000" } });
    fireEvent.click(screen.getByRole("button", { name: "Save Want A a month" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toMatchObject({ url: "/api/wants/monthly", body: { goal_id: "a", monthly: "3,000" } });
  });

  test("an unsaved monthly amount holds the side actions until it is saved", async () => {
    serve();
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want B" }));
    const side = () => screen.getByRole("button", { name: "Pause Want B" }).closest("fieldset")!;
    expect(side().disabled).toBe(false);
    fireEvent.change(screen.getByRole("textbox", { name: "Want B a month" }), { target: { value: "3,000" } });
    expect(side().disabled).toBe(true);
    expect(side().contains(screen.getByRole("button", { name: "Bought Want B" }))).toBe(true);
    expect(screen.getByText("Save the monthly amount first.")).toBeTruthy();
  });

  test("bought, paid from Kotak, names the withdrawal and its own figure", async () => {
    const plan = { accounts: [{ account_id: "hdfc", name: "HDFC", role: "spending" }, { account_id: "kotak", name: "Kotak", role: "reserve" }] };
    const f = fakeFetch({ "/api/wants": wants, "/api/moves/list": [], "/api/money/questions": [question({})], "/api/dashboard/summary": plan }, () => ({ ...wants, say: "Bought" }));
    globalThis.fetch = f.fetch;
    const posts = f.posts;
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want B" }));
    fireEvent.click(screen.getByRole("button", { name: "Bought Want B" }));
    fireEvent.click(await screen.findByRole("radio", { name: "Kotak" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Which withdrawal" }), { target: { value: "debit" } });
    fireEvent.click(screen.getByRole("button", { name: "Save bought" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toMatchObject({ url: "/api/wants/bought", body: { goal_id: "b", price_paise: 100_000, paid_from: { from: "reserve", txn_id: "debit" } } });
  });

  test("bought on a card keeps its money in Kotak for the card's bill", async () => {
    const plan = { accounts: [{ account_id: "hdfc", name: "HDFC", role: "spending" }, { account_id: "kotak", name: "Kotak", role: "reserve" }] };
    const cards = { cards: [{ card_id: "main", card_name: "Main Card", card_bank: "HDFC", card_primary_color: 0, card_secondary_color: 0, last_total_due_paise: 0, last_delta_paise: 0, last_4_digits: "7420" }] };
    const f = fakeFetch({ "/api/wants": wants, "/api/moves/list": [], "/api/money/questions": [], "/api/dashboard/summary": plan, "/api/card/get_all_cards": cards }, () => ({ ...wants, say: "Bought" }));
    globalThis.fetch = f.fetch;
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want B" }));
    fireEvent.click(screen.getByRole("button", { name: "Bought Want B" }));
    fireEvent.click(await screen.findByRole("radio", { name: "A card" }));
    await waitFor(() => expect(screen.getByRole("option", { name: "Main Card" })).toBeTruthy());
    fireEvent.change(screen.getByRole("combobox", { name: "Which card" }), { target: { value: "main" } });
    fireEvent.change(screen.getByRole("textbox", { name: "Price" }), { target: { value: "4,000" } });
    expect(screen.getByText(/Up to ₹7,000 stays in Kotak for the card bill/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Save bought" }));
    await waitFor(() => expect(f.posts.length).toBe(1));
    expect(f.posts[0]!).toMatchObject({ url: "/api/wants/bought", body: { goal_id: "b", price: "4,000", paid_from: { from: "card", card_id: "main" } } });
  });

  test("bought from the spending account sends the price as typed", async () => {
    const posts = serve();
    renderPage(<Wants />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit want Want B" }));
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

  test("a moved take back the server marks blocked says so, in the server's words", async () => {
    // S3-R29: the server decides it (the tap and the answer to that debit disagree); the web only
    // shows its sentence and points to the question.
    const text = "Your answer to ₹1,000 leaving Kotak on 10 Dec says it wasn't money moved to HDFC; this tap says it was. The bank can't show the move until one of them changes.";
    const moved: TakeBackOut = { ...waiting, moved_on: "2026-12-10", text: "Moved ₹1,000 from Kotak to HDFC on 10 Dec", blocked: { txn_id: "debit", text } };
    serve({ ...wants, take_backs: [moved] });
    renderPage(<Wants />);
    const row = await screen.findByRole("listitem", { name: "Take back from Want B" });
    expect(within(row).getByText(text)).toBeTruthy();
    expect(within(row).getByRole("link", { name: "Fix it in What was it?" }).getAttribute("href")).toBe("#question-debit");
    expect(within(row).queryByRole("button", { name: "I moved it" })).toBeNull();
  });

  test("a moved take back the server does not mark says nothing more, whatever the questions hold", async () => {
    const moved: TakeBackOut = { ...waiting, moved_on: "2026-12-10", text: "Moved ₹1,000 from Kotak to HDFC on 10 Dec" };
    const invested = question({ answered_paise: 100_000, due_paise: 0, parts: [{ kind: "invested", amount_paise: 100_000, goal_id: null, commitment_id: null }] });
    serve({ ...wants, take_backs: [moved] }, [], [invested]);
    renderPage(<Wants />);
    const row = await screen.findByRole("listitem", { name: "Take back from Want B" });
    expect(within(row).queryByRole("link")).toBeNull();
    expect(row.textContent).not.toMatch(/disagree|can't show/);
  });

  test("envelope money is never called spendable", async () => {
    serve();
    renderPage(<Wants />);
    await screen.findByRole("listitem", { name: "Want B" });
    expect(document.body.textContent ?? "").not.toMatch(/spendable|safe to spend/i);
  });
});
