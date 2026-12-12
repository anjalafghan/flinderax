import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { QuestionView } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Questions } from "./Questions";

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown; key: string | null }[];

const gift: QuestionView = {
  txn_id: "gift",
  account_id: "kotak",
  account_name: "Kotak",
  on: "2026-12-08",
  merchant: "Merchant A",
  amount_paise: 245_000,
  answered_paise: 0,
  free_before_paise: 0,
  took_goal_money_paise: 0,
  draws: [],
  before_answers: [],
  text: "₹2,450 left Kotak on 8 Dec. What was it?",
  parts: [],
  reopened: false,
  choices: {
    kinds: ["want", "want_from_savings", "need", "invested", "moved_to_spending"],
    want_goals: [{ id: "shoes", name: "Want A" }],
    need_goals: [{ id: "em", name: "Emergency" }],
    bills: [{ id: "ins", name: "Insurance" }],
    spending_account: "HDFC",
    split: true,
  },
};

beforeEach(() => {
  posts = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      const headers = new Headers(init.headers);
      posts.push({ url, body: JSON.parse(String(init.body)), key: headers.get("Idempotency-Key") });
      return new Response("{}", { status: 200 });
    }
    return new Response(JSON.stringify([gift]), { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const amount = (n: number, text: string) =>
  fireEvent.change(screen.getByRole("textbox", { name: `Amount ${n}` }), { target: { value: text } });
const kind = (n: number, value: string) =>
  fireEvent.change(screen.getByRole("combobox", { name: `What part ${n} was` }), { target: { value } });

describe("Questions", () => {
  test("asks in the engine's words, with the five choices and Split", async () => {
    renderPage(<Questions />);
    expect(await screen.findByText("₹2,450 left Kotak on 8 Dec. What was it?")).toBeTruthy();
    for (const name of ["A want", "A want, from savings", "A need or a bill", "Invested", "Moved to HDFC", "Split"])
      expect(screen.getByRole("button", { name })).toBeTruthy();
  });

  test("one tap answers Invested with an Idempotency-Key", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Invested" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/money/questions/answer");
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [{ kind: "invested", amount_paise: 245_000, goal_id: null, commitment_id: null }] });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("Split saves only when the parts add up to the debit", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Split" }));
    fireEvent.click(screen.getByRole("button", { name: "Add a part" }));
    kind(1, "invested");
    amount(1, "2,000");
    kind(2, "want_from_savings");
    amount(2, "400");
    const save = screen.getByRole("button", { name: "Save the split" }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    expect(screen.getByText("₹50 still to place")).toBeTruthy();
    amount(2, "450");
    expect(save.disabled).toBe(false);
    fireEvent.click(save);
    await waitFor(() => expect(posts.length).toBe(1));
    const body = posts[0]!.body as { parts: { amount_paise: number; kind: string }[] };
    expect(body.parts.reduce((s, p) => s + p.amount_paise, 0)).toBe(245_000);
    expect(body.parts.map((p) => p.kind)).toEqual(["invested", "want_from_savings"]);
    expect(posts[0]!.key).toBeTruthy();
  });

  test("a split starts on the first choice", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "Split" }));
    expect((screen.getByRole("combobox", { name: "What part 1 was" }) as HTMLSelectElement).value).toBe("want");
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
    fireEvent.click(await screen.findByRole("button", { name: "Invested" }));
    await waitFor(() => expect(posts.length).toBe(2), { timeout: 3000 });
    expect(posts[1]!.key).toBe(posts[0]!.key);
    await waitFor(() => expect((screen.getByRole("button", { name: "Invested" }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "Invested" }));
    await waitFor(() => expect(posts.length).toBe(3));
    expect(posts[2]!.key).not.toBe(posts[0]!.key);
  });

  test("a failed load says so", async () => {
    globalThis.fetch = (async () => new Response(JSON.stringify({ message: "Not now" }), { status: 500 })) as unknown as typeof fetch;
    renderPage(<Questions />);
    expect(await screen.findByRole("alert")).toBeTruthy();
  });

  test("a want names its envelope before it is saved", async () => {
    renderPage(<Questions />);
    fireEvent.click(await screen.findByRole("button", { name: "A want" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Which want" }), { target: { value: "goal:shoes" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_id: "gift", parts: [{ kind: "want", amount_paise: 245_000, goal_id: "shoes", commitment_id: null }] });
  });

  test("a question open again after an undo reads so, with its earlier parts pre-filled", async () => {
    // S3-R19 Minor A: the stored answer no longer fits, so nothing of it counts (answered ₹0), but
    // its parts are still there: not an error, a question to finish.
    const reopened: QuestionView = {
      ...gift,
      reopened: true,
      parts: [
        { kind: "invested", amount_paise: 200_000, goal_id: null, commitment_id: null },
        { kind: "moved_to_spending", amount_paise: 45_000, goal_id: null, commitment_id: null },
      ],
    };
    globalThis.fetch = (async (_: RequestInfo | URL, init?: RequestInit) => {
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
    expect((screen.getByRole("combobox", { name: "What part 1 was" }) as HTMLSelectElement).value).toBe("invested");
    expect((screen.getByRole("textbox", { name: "Amount 1" }) as HTMLInputElement).value).toBe("2000");
    expect((screen.getByRole("combobox", { name: "What part 2 was" }) as HTMLSelectElement).value).toBe("moved_to_spending");
    expect((screen.getByRole("textbox", { name: "Amount 2" }) as HTMLInputElement).value).toBe("450");
    fireEvent.click(screen.getByRole("button", { name: "Save the split" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect((posts[0]!.body as { parts: unknown[] }).parts).toEqual(reopened.parts);
  });

  test("a part-answered question is not called open again: only the server's reopened is", async () => {
    // M6: parts on an open question alone are not a reopened one (money from before, a part left).
    const part: QuestionView = { ...gift, answered_paise: 100_000, parts: [{ kind: "invested", amount_paise: 100_000, goal_id: null, commitment_id: null }] };
    globalThis.fetch = (async () => new Response(JSON.stringify([part]), { status: 200 })) as unknown as typeof fetch;
    renderPage(<Questions />);
    await screen.findByText(gift.text);
    expect(screen.queryByText("Open again, earlier parts pre-filled")).toBeNull();
  });
});
