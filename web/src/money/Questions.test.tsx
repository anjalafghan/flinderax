import { paiseToInput } from "@/utils/money";
import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { QuestionView } from "@/services/generated";
import { renderPage } from "@/test/page";
import { PastAnswers, Question } from "./Questions";
import { useClearAnswer, useQuestions } from "./api";
import { current as toasts, dismiss } from "@/components/ui/toast";
import { pickers } from "./picker/fixtures";

/** Every open question, as `ToReview` asks each, and the past answers under them. */
function Questions() {
  const q = useQuestions();
  const clear = useClearAnswer();
  if (q.error) return <p role="alert">{q.error.message}</p>;
  return (
    <>
      {(q.data ?? []).filter((x) => x.due_paise > 0).map((x) => <Question key={x.txn_id} q={x} onUndo={() => clear.submit({ txn_id: x.txn_id })} />)}
      <PastAnswers />
    </>
  );
}

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown; key: string | null }[];
/** Every split tally asked for (its amounts), and how long the stand-in takes to answer one. */
let tallies: string[][];
let tallyDelay: (amounts: string[]) => number;

const gift: QuestionView = {
  txn_id: "gift",
  account_id: "kotak",
  account_name: "Kotak",
  on: "2026-12-08",
  merchant: "Merchant A",
  amount_paise: 238_000,
  answered_paise: 0,
  due_paise: 238_000,
  free_before_paise: 0,
  took_goal_money_paise: 0,
  draws: [],
  before_answers: [],
  text: "₹2,380 left Kotak on 8 Dec. What was it?",
  parts: [],
  reopened: false,
  category: "uncategorized",
  picker: pickers.gift,
  guess: "savings",
  start: [],
  said: [],
};

beforeEach(() => {
  posts = [];
  tallies = [];
  tallyDelay = () => 0;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    // The split's running total (the server's `split_tally`), stood in for here: plain amounts only.
    if (url.endsWith("/api/money/questions/split/tally")) {
      const { amounts } = JSON.parse(String(init!.body)) as { amounts: string[] };
      tallies.push(amounts);
      await new Promise((r) => setTimeout(r, tallyDelay(amounts)));
      let placed = 0;
      let problem: string | null = null;
      amounts.forEach((a, i) => {
        const t = a.replace(/[₹,\s]/g, "");
        if (t === "") return;
        if (/^\d+$/.test(t)) placed += Number(t) * 100;
        else problem ??= `Part ${i + 1}: That amount didn't look right.`;
      });
      return new Response(JSON.stringify({ due_paise: gift.due_paise, placed_paise: placed, left_paise: gift.due_paise - placed, problem }), { status: 200 });
    }
    if (init?.method === "POST") {
      const headers = new Headers(init.headers);
      posts.push({ url, body: JSON.parse(String(init.body)), key: headers.get("Idempotency-Key") });
      return new Response("{}", { status: 200 });
    }
    return new Response(JSON.stringify([gift]), { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  // A toast outlives its test (it sits in a module store), so another file would find its Undo.
  for (const n of toasts()) dismiss(n.id);
  cleanup();
  globalThis.fetch = realFetch;
});

const amount = (n: number, text: string) =>
  fireEvent.change(screen.getByRole("textbox", { name: `Amount ${n}` }), { target: { value: text } });
const kind = (n: number, value: string) =>
  fireEvent.change(screen.getByRole("combobox", { name: `What part ${n} was` }), { target: { value } });
/** The answer's toast has come: the write is over and settled. */
const answered = async (title: string) => {
  await waitFor(() => {
    if (!toasts().some((x) => x.title === title)) throw new Error("no toast yet");
  });
  // The picker holds a double tap off for a moment.
  await act(() => new Promise((r) => setTimeout(r, 300)));
};
const part = (kind: string, amount_paise = 238_000, goal_id: string | null = null, commitment_id: string | null = null) => ({ kind, amount_paise, goal_id, commitment_id });

describe("Questions", () => {
  test("asks in plain words: From savings first and inverted, the payee in the question, Split last", async () => {
    const { container } = renderPage(<Questions />);
    expect(await screen.findByText("₹2,380 to Merchant A on 8 Dec. What was it?")).toBeTruthy();
    expect(screen.getByText("From Kotak")).toBeTruthy();
    const names = ["From savings", "Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested", "Split"];
    expect([...container.querySelectorAll("article button")].map((b) => b.textContent)).toEqual(names);
    expect(screen.getByRole("button", { name: "From savings" }).className).toContain("bg-foreground");
    expect(screen.getByRole("button", { name: "From savings" }).getAttribute("aria-pressed")).toBe("true");
    expect(container.textContent).not.toMatch(/\bwants?\b|\bneeds?\b/i);
  });

  test("a note starting with DATE guesses A date", async () => {
    globalThis.fetch = (async () => new Response(JSON.stringify([{ ...gift, merchant: "DATE dinner Bastian", guess: "date" }]), { status: 200 })) as unknown as typeof fetch;
    renderPage(<Questions />);
    expect((await screen.findByRole("button", { name: "A date" })).getAttribute("aria-pressed")).toBe("true");
  });

  test("From savings is one tap: spent from savings, the same as before", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "From savings" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/money/questions/answer");
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [part("want_from_savings")] });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("Just spending is one tap: your own money paid from Kotak (S5-R1)", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Just spending" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [part("myself")] });
  });

  test("A date is one tap: spent from savings, the row filed under Dates", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "A date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "gift", dates: true, parts: [part("want_from_savings")] });
  });

  test("a bill names the payment, or Not one in particular (Minor 2)", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "A bill or fixed payment" }));
    const save = screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    fireEvent.change(screen.getByRole("combobox", { name: "Which fixed payment" }), { target: { value: "bill:ins" } });
    fireEvent.click(save);
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [part("need", 238_000, null, "ins")] });
    await answered("A bill or fixed payment: Merchant A");
    fireEvent.click(screen.getByRole("button", { name: "A bill or fixed payment" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Which fixed payment" }), { target: { value: "need:" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.body).toEqual({ txn_id: "gift", parts: [part("need")] });
  });

  test("Saved or invested asks how: Invested, or the money moved to HDFC (PF-I8)", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Saved or invested" }));
    const how = screen.getByRole("combobox", { name: "How it was saved" }) as HTMLSelectElement;
    expect([...how.options].map((o) => o.text)).toEqual(["Pick one", "Invested", "Money moved to HDFC"]);
    fireEvent.change(how, { target: { value: "moved" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [part("moved_to_spending")] });
  });

  test("Saved or invested with only Invested is one tap with an Idempotency-Key", async () => {
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      if (init?.method === "POST") {
        posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
        return new Response("{}", { status: 200 });
      }
      return new Response(JSON.stringify([{ ...gift, picker: pickers.gift_one_way }]), { status: 200 });
    }) as unknown as typeof fetch;
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Saved or invested" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [part("invested")] });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("money from before offers no A date, no Just spending and no Split, and keeps the server's sentence", async () => {
    const old: QuestionView = { ...gift, txn_id: "before:kotak", text: "₹2,380 went before 1 Dec. What was it?", picker: pickers.before };
    globalThis.fetch = (async () => new Response(JSON.stringify([old]), { status: 200 })) as unknown as typeof fetch;
    const { container } = renderPage(<Questions />);
    expect(await screen.findByText("₹2,380 went before 1 Dec. What was it?")).toBeTruthy();
    expect([...container.querySelectorAll("article button")].map((b) => b.textContent)).toEqual(["From savings", "A goal", "A bill or fixed payment", "Saved or invested"]);
  });

  test("a second tap while pending sends nothing", async () => {
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      if (init?.method === "POST") {
        posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
        return new Promise<Response>(() => {});
      }
      return new Response(JSON.stringify([gift]), { status: 200 });
    }) as unknown as typeof fetch;
    renderPage(<Questions />);
    const tap = await screen.findByRole("button", { name: "From savings" });
    fireEvent.click(tap);
    fireEvent.click(tap);
    fireEvent.click(screen.getByRole("button", { name: "Just spending" }));
    await waitFor(() => expect((screen.getByRole("button", { name: "From savings" }) as HTMLButtonElement).disabled).toBe(true));
    fireEvent.click(screen.getByRole("button", { name: "Just spending" }));
    expect(posts.length).toBe(1);
  });

  test("an answer says so with an Undo that clears it", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Just spending" }));
    await waitFor(() => expect(posts.length).toBe(1));
    const note = await waitFor(() => {
      const n = toasts().find((x) => x.title === "Just spending: Merchant A");
      if (!n) throw new Error("no toast yet");
      return n;
    });
    expect(note.action?.label).toBe("Undo");
    note.action!.onClick();
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.url).toBe("/api/money/questions/clear");
    expect(posts[1]!.body).toEqual({ txn_id: "gift" });
  });

  test("Split sends the amounts as typed; the server keeps the running total", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Split" }));
    fireEvent.click(screen.getByRole("button", { name: "Add a part" }));
    kind(1, "saved");
    amount(1, "2,000");
    kind(2, "savings");
    const save = screen.getByRole("button", { name: "Save the split" }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    expect(await screen.findByText("₹380 still to place")).toBeTruthy();
    amount(2, "abc");
    expect(await screen.findByText("Part 2: That amount didn't look right.")).toBeTruthy();
    expect(save.disabled).toBe(true);
    amount(2, "500");
    expect(await screen.findByText("₹120 too much")).toBeTruthy();
    expect(save.disabled).toBe(true);
    amount(2, "380");
    expect(await screen.findByText("Adds up to ₹2,380")).toBeTruthy();
    await waitFor(() => expect(save.disabled).toBe(false));
    fireEvent.click(save);
    await waitFor(() => expect(posts.length).toBe(1));
    const body = posts[0]!.body as { parts: { amount?: string; amount_paise?: number; kind: string }[] };
    expect(body.parts.map((p) => p.amount)).toEqual(["2,000", "380"]);
    expect(body.parts.every((p) => p.amount_paise === undefined)).toBe(true);
    expect(body.parts.map((p) => p.kind)).toEqual(["invested", "want_from_savings"]);
    expect(posts[0]!.key).toBeTruthy();
  });

  // Re-review n3: the running total is asked for once typing pauses, and a late answer to older
  // amounts never replaces the answer to what is typed now.
  test("the split's total waits for a pause in typing and ignores late answers", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Split" }));
    for (const t of ["2", "20", "200", "2,000"]) amount(1, t);
    expect(await screen.findByText("₹380 still to place")).toBeTruthy();
    expect(tallies).toEqual([["2,000"]]);
    // An answer for "1" that comes back after the one for "2,380".
    tallyDelay = (a) => (a[0] === "1" ? 600 : 0);
    amount(1, "1");
    await act(() => new Promise((r) => setTimeout(r, 400)));
    amount(1, "2,380");
    expect(await screen.findByText("Adds up to ₹2,380")).toBeTruthy();
    await act(() => new Promise((r) => setTimeout(r, 700)));
    expect(screen.getByText("Adds up to ₹2,380")).toBeTruthy();
    expect(screen.queryByText("₹2,379 still to place")).toBeNull();
  });

  test("a split starts on the first choice, and a date is not a part", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Split" }));
    expect((screen.getByRole("combobox", { name: "What part 1 was" }) as HTMLSelectElement).value).toBe("savings");
    const options = [...(screen.getByRole("combobox", { name: "What part 1 was" }) as HTMLSelectElement).options].map((o) => o.text);
    expect(options).toEqual(["From savings", "Just spending", "A goal", "A bill or fixed payment", "Saved or invested"]);
  });

  test("one key per submit: a retry after no signal reuses it, a new submit gets a new one", async () => {
    let fails = 1;
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      if (init?.method === "POST") {
        posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
        if (fails-- > 0) throw new TypeError("Failed to fetch");
        return new Response("{}", { status: 200 });
      }
      return new Response(JSON.stringify([gift]), { status: 200 });
    }) as unknown as typeof fetch;
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "From savings" }));
    await waitFor(() => expect(posts.length).toBe(2), { timeout: 3000 });
    expect(posts[1]!.key).toBe(posts[0]!.key);
    await waitFor(() => expect((screen.getByRole("button", { name: "From savings" }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "From savings" }));
    await waitFor(() => expect(posts.length).toBe(3));
    expect(posts[2]!.key).not.toBe(posts[0]!.key);
  });

  test("a failed load says so", async () => {
    globalThis.fetch = (async () => new Response(JSON.stringify({ message: "Not now" }), { status: 500 })) as unknown as typeof fetch;
    renderPage(<Questions />);
    expect(await screen.findByRole("alert")).toBeTruthy();
  });

  test("a goal names the envelope (or the goal) before it is saved", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "A goal" }));
    fireEvent.change(screen.getByRole("combobox", { name: "What you saved for" }), { target: { value: "want:shoes" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [part("want", 238_000, "shoes")] });
    await answered("A goal: Merchant A");
    fireEvent.click(screen.getByRole("button", { name: "A goal" }));
    fireEvent.change(screen.getByRole("combobox", { name: "What you saved for" }), { target: { value: "need:em" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.body).toEqual({ txn_id: "gift", parts: [part("need", 238_000, "em")] });
  });

  test("an answer reads in the server's words, each part with its amount", async () => {
    const done: QuestionView = {
      ...gift,
      answered_paise: 238_000,
      due_paise: 0,
      parts: [part("need", 200_000, null, "ins") as QuestionView["parts"][number], part("invested", 38_000) as QuestionView["parts"][number]],
      said: [
        { words: "Insurance", amount_paise: 200_000 },
        { words: "Invested", amount_paise: 38_000 },
      ],
    };
    globalThis.fetch = (async () => new Response(JSON.stringify([done]), { status: 200 })) as unknown as typeof fetch;
    renderPage(<Questions />);
    expect(await screen.findByText("Answered: Insurance ₹2,000, Invested ₹380")).toBeTruthy();
  });

  test("a question open again after an undo reads so, with its earlier parts pre-filled", async () => {
    // S3-R19 Minor A: the stored answer no longer fits, so nothing of it counts (answered ₹0), but
    // its parts are still there: not an error, a question to finish.
    const reopened: QuestionView = {
      ...gift,
      reopened: true,
      parts: [
        { kind: "invested", amount_paise: 193_000, goal_id: null, commitment_id: null },
        { kind: "moved_to_spending", amount_paise: 45_000, goal_id: null, commitment_id: null },
      ],
      start: [
        { pot: "saved", pick: "invested", amount_paise: 193_000 },
        { pot: "saved", pick: "moved", amount_paise: 45_000 },
      ],
      guess: "split",
    };
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      if (String(input).endsWith("/split/tally")) return new Response(JSON.stringify({ due_paise: 238_000, placed_paise: 238_000, left_paise: 0, problem: null }), { status: 200 });
      if (init?.method === "POST") {
        posts.push({ url: "", body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
        return new Response("{}", { status: 200 });
      }
      return new Response(JSON.stringify([reopened]), { status: 200 });
    }) as unknown as typeof fetch;
    const { container } = renderPage(<Questions />);
    expect(await screen.findByText("Open again, earlier parts pre-filled")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(container.querySelector("#question-gift")).toBeTruthy();
    expect((screen.getByRole("combobox", { name: "What part 1 was" }) as HTMLSelectElement).value).toBe("saved");
    expect((screen.getByRole("combobox", { name: "Which one, part 1" }) as HTMLSelectElement).value).toBe("invested");
    expect((screen.getByRole("textbox", { name: "Amount 1" }) as HTMLInputElement).value).toBe("1930");
    expect((screen.getByRole("combobox", { name: "What part 2 was" }) as HTMLSelectElement).value).toBe("saved");
    expect((screen.getByRole("combobox", { name: "Which one, part 2" }) as HTMLSelectElement).value).toBe("moved");
    expect((screen.getByRole("textbox", { name: "Amount 2" }) as HTMLInputElement).value).toBe("450");
    fireEvent.click(screen.getByRole("button", { name: "Save the split" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect((posts[0]!.body as { parts: unknown[] }).parts).toEqual(reopened.parts.map(({ amount_paise, ...p }) => ({ ...p, amount: paiseToInput(amount_paise) })));
  });

  test("a part-answered question is not called open again: only the server's reopened is", async () => {
    // M6: parts on an open question alone are not a reopened one (money from before, a part left).
    const part: QuestionView = { ...gift, answered_paise: 100_000, due_paise: 138_000, picker: pickers.gift_part_answered, start: [{ pot: "saved", pick: "invested", amount_paise: 100_000 }], guess: "split", parts: [{ kind: "invested", amount_paise: 100_000, goal_id: null, commitment_id: null }] };
    globalThis.fetch = (async () => new Response(JSON.stringify([part]), { status: 200 })) as unknown as typeof fetch;
    renderPage(<Questions />);
    await screen.findByText("₹1,380 to Merchant A on 8 Dec. What was it?");
    expect(screen.queryByText("Open again, earlier parts pre-filled")).toBeNull();
  });
});
