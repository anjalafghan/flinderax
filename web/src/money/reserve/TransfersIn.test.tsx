import { afterEach, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { Transfer } from "@/services/generated";
import { renderPage } from "@/test/page";
import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { TransfersIn } from "./TransfersIn";

afterEach(() => {
  cleanup();
  restoreFetch();
});

const t = (over: Partial<Transfer>): Transfer => ({
  txn_id: "c1",
  occurred_on: "2026-12-02",
  account_name: "Kotak",
  amount_paise: 2_000_000,
  purpose: "savings",
  savings_paise: 2_000_000,
  card_paise: 0,
  tapped: false,
  confirmed: false,
  ...over,
});

test("each unconfirmed credit into the reserve asks what it was for, with the server's guess picked", async () => {
  const posts = fakeApi({
    "/api/moves/transfers": [
      t({}),
      t({ txn_id: "c2", amount_paise: 3_000_000, purpose: "mixed", savings_paise: 1_000_000, card_paise: 2_000_000 }),
      t({ txn_id: "c3", confirmed: true }),
    ],
  });
  renderPage(<TransfersIn />);
  expect(await screen.findByText("Money moved into Kotak")).toBeTruthy();
  expect(screen.getByText("2 to check")).toBeTruthy();
  const first = screen.getByRole("radiogroup", { name: "What the ₹20,000 on 2 Dec was for" });
  expect(first.querySelector('[aria-checked="true"]')?.textContent).toBe("Savings");
  expect(screen.getByText("₹10,000 savings + ₹20,000 card")).toBeTruthy();
  fireEvent.click(screen.getAllByRole("radio", { name: "Not mine" })[0]!);
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!).toMatchObject({ url: "/api/moves/purpose", body: { txn_id: "c1", purpose: "none" } });
});

test("nothing to check, no card", async () => {
  fakeApi({ "/api/moves/transfers": [t({ confirmed: true })] });
  const { container } = renderPage(<TransfersIn />);
  await act(() => new Promise((r) => setTimeout(r, 20)));
  expect(container.textContent).toBe("");
});
