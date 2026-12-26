import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { MoveRow } from "@/services/generated";
import { renderPage } from "@/test/page";
import { partlySeen } from "./api";
import { MovedLess } from "./MovedLess";

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown; key: string | null }[];

/** A ₹20,000 tap into Kotak of which the bank has shown ₹12,000. */
const tap: MoveRow = {
  move_id: "tap1",
  kind: "allocation",
  key: "2026-12-02",
  amount_paise: 2_000_000,
  mode: "moved",
  from_account_id: "hdfc",
  to_account_id: "kotak",
  created_at: "2026-12-10T04:30:00Z",
  source: "tap",
  to_txn_id: "c1",
  unseen_paise: 800_000,
  seen_paise: 1_200_000,
  can_undo: true,
};

beforeEach(() => {
  posts = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") {
      posts.push({ url: String(input), body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response("{}", { status: 200 });
    }
    return new Response("[]", { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("MovedLess", () => {
  test("asks first, in the server's figures, then shrinks the tap once with an Idempotency-Key", async () => {
    renderPage(<MovedLess tap={tap} name="Kotak" />);
    fireEvent.click(screen.getByRole("button", { name: "I moved less" }));
    expect(screen.getByText("Only ₹12,000 reached Kotak?")).toBeTruthy();
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Yes, I moved ₹12,000" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/moves/less");
    expect(posts[0]!.body).toEqual({ move_id: "tap1" });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("cancel sends nothing", () => {
    renderPage(<MovedLess tap={tap} name="Kotak" />);
    fireEvent.click(screen.getByRole("button", { name: "I moved less" }));
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("button", { name: "I moved less" })).toBeTruthy();
    expect(posts.length).toBe(0);
  });

  test("only taps the bank has shown part of, into the account, are offered", () => {
    const none = { ...tap, move_id: "tap2", seen_paise: 0, unseen_paise: 2_000_000 };
    const done = { ...tap, move_id: "tap3", seen_paise: 2_000_000, unseen_paise: 0 };
    const elsewhere = { ...tap, move_id: "tap4", to_account_id: "other" };
    expect(partlySeen([tap, none, done, elsewhere], "kotak").map((m) => m.move_id)).toEqual(["tap1"]);
  });
});
