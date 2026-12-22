import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { renderPage } from "@/test/page";
import { SnapshotForm } from "./SnapshotForm";

const realFetch = globalThis.fetch;

type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];

/** Every POST answers `reply`; anything else (the plan's refresh) answers `{}`. */
function serve(reply: { status: number; body: unknown } = { status: 200, body: { snapshot_id: "s1", transaction_id: "s1", status: true } }) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") {
      const headers = new Headers(init.headers);
      posts.push({ url: String(input), body: JSON.parse(String(init.body)) as Record<string, unknown>, key: headers.get("Idempotency-Key") });
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }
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

const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const record = () => fireEvent.click(screen.getByRole("button", { name: "Record" }));

describe("Record today's figures", () => {
  test("posts the rupees as typed, with an Idempotency-Key; the server turns them into paise", async () => {
    serve();
    renderPage(<SnapshotForm cardId="card1" isFirst={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Type them in" }));
    expect(screen.getByRole("heading", { name: "Record today's figures" })).toBeTruthy();
    type("Statement due", "12,345.50");
    type("Outstanding", "₹7,500");
    type("Spent, not yet billed", "100.5");
    record();
    await waitFor(() => expect(posts.length).toBe(1));
    const p = posts[0]!;
    expect(p.url).toBe("/api/card/snapshot");
    expect(p.key).toBeTruthy();
    // Text, never paise: the blank credit is left out, and no starting-balance flag for a card with figures.
    expect(p.body).toEqual({ card_id: "card1", total_due: "12,345.50", outstanding: "₹7,500", unbilled_spent: "100.5" });
    expect(await screen.findByRole("status")).toHaveTextContent("Recorded.");
    // Saved: the form closes, and opens empty next time.
    expect(screen.queryByLabelText("Statement due")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Type them in" }));
    expect((screen.getByLabelText("Statement due") as HTMLInputElement).value).toBe("");
  });

  test("a figure the server can't read is refused with its message, inline, and the typing stays", async () => {
    serve({ status: 422, body: { code: "unprocessable", message: "Statement due: That amount didn't look right.", field: "total_due" } });
    renderPage(<SnapshotForm cardId="card1" isFirst={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Type them in" }));
    type("Statement due", "12.345");
    type("Outstanding", "1");
    record();
    expect(await screen.findByRole("alert")).toHaveTextContent("Statement due: That amount didn't look right.");
    expect((screen.getByLabelText("Statement due") as HTMLInputElement).value).toBe("12.345");
  });

  test("Record waits for both the statement due and the outstanding", () => {
    serve();
    renderPage(<SnapshotForm cardId="card1" isFirst={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Type them in" }));
    const button = screen.getByRole("button", { name: "Record" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    type("Statement due", "5,000");
    expect(button.disabled).toBe(true);
    type("Outstanding", "  ");
    expect(button.disabled).toBe(true);
    type("Outstanding", "7,500");
    expect(button.disabled).toBe(false);
  });

  test("the starting-balance box shows only for a card with no figure yet, on by default", async () => {
    serve();
    const first = renderPage(<SnapshotForm cardId="card1" isFirst />);
    const box = screen.getByLabelText("This is what I owed before joy tracked the card") as HTMLInputElement;
    expect(box.checked).toBe(true);
    fireEvent.click(box);
    type("Statement due", "0");
    type("Outstanding", "2,000");
    record();
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ card_id: "card1", total_due: "0", outstanding: "2,000", starting_balance: false });
    first.unmount();
    renderPage(<SnapshotForm cardId="card1" isFirst={false} />);
    expect(screen.queryByLabelText("This is what I owed before joy tracked the card")).toBeNull();
  });

  test("each submit has its own key", async () => {
    serve();
    renderPage(<SnapshotForm cardId="card1" isFirst={false} />);
    for (const v of ["1", "2"]) {
      fireEvent.click(await screen.findByRole("button", { name: "Type them in" }));
      type("Statement due", v);
      type("Outstanding", v);
      record();
      await waitFor(() => expect(posts.length).toBe(Number(v)));
    }
    expect(posts[0]!.key).not.toBe(posts[1]!.key);
  });
});
