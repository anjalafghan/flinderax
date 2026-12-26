import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { CardPaymentOut } from "@/services/generated";
import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { renderPage } from "@/test/page";
import { CardPaymentAsk } from "./CardPayment";
import { Payments } from "./cards/Payments";

afterEach(() => {
  cleanup();
  restoreFetch();
});

const q: CardPaymentOut = {
  txn_id: "t1",
  on: "2026-12-24",
  amount_paise: 499_700,
  text: "₹4,997 went to CRED Club on 24 Dec. Which card was it for?",
  cards: [
    { card_id: "cred", name: "Cred Card", last_4_digits: "4321", to_pay_paise: 500_042 },
    { card_id: "main", name: "Main Card", last_4_digits: "8765", to_pay_paise: 900_000 },
  ],
};

test("the closest bill is one tap", async () => {
  const posts = fakeApi({});
  renderPage(<CardPaymentAsk q={q} onUndo={() => {}} />);
  expect(screen.getByText(q.text)).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Main Card/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /Cred Card · •• 4321.*₹5,000\.42 to pay/ }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.url).toBe("/api/money/card_payments/answer");
  expect(posts[0]!.body).toEqual({ txn_id: "t1", card_id: "cred" });
  expect(posts[0]!.key).toBeTruthy();
});

test("another card, or none of them, is behind Something else", async () => {
  const posts = fakeApi({});
  renderPage(<CardPaymentAsk q={q} onUndo={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Something else" }));
  expect(screen.getByRole("button", { name: /Main Card/ })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Not one of my cards" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.body).toEqual({ txn_id: "t1", card_id: null });
});

test("only a payment the person placed can be taken back", async () => {
  const posts = fakeApi({});
  renderPage(
    <Payments
      payments={[
        { txn_id: "t1", on: "2026-12-24", amount_paise: 499_700, paid_from: "Kotak savings" },
        { txn_id: "t2", on: "2026-12-23", amount_paise: 100, paid_from: null },
      ]}
    />,
  );
  const undo = screen.getAllByRole("button", { name: "Not this card" });
  expect(undo.length).toBe(1);
  fireEvent.click(undo[0]!);
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.url).toBe("/api/money/card_payments/clear");
  expect(posts[0]!.body).toEqual({ txn_id: "t1" });
});
