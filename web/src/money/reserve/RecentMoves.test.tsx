import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { AutoPostingsOut, MoveRow } from "@/services/generated";
import { renderPage } from "@/test/page";
import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { RecentMoves } from "./RecentMoves";

afterEach(() => {
  cleanup();
  restoreFetch();
});

const move = (over: Partial<MoveRow>): MoveRow => ({
  move_id: "m1",
  kind: "allocation",
  key: "2026-12-01",
  amount_paise: 500_000,
  mode: "moved",
  from_account_id: "hdfc",
  to_account_id: "kotak",
  created_at: "2026-12-10T04:30:00Z",
  source: "tap",
  to_txn_id: null,
  unseen_paise: 500_000,
  seen_paise: 0,
  can_undo: true,
  ...over,
});
const auto: AutoPostingsOut = {
  enabled: true,
  items: [
    { occurs_on: "2026-12-05", label: "Rent", account_name: "HDFC", amount_paise: -1_500_000 },
    { occurs_on: "2026-12-01", label: "Salary", account_name: "HDFC", amount_paise: 20_000_000 },
  ],
};

test("what you recorded, undone only where the server allows", async () => {
  const posts = fakeApi({
    "/api/moves/list": [move({}), move({ move_id: "m2", kind: "card_bill", mode: "already_covered", source: "bank", can_undo: false, amount_paise: 300_000 })],
    "/api/moves/auto": auto,
  });
  renderPage(<RecentMoves />);
  const list = await screen.findByRole("list", { name: "What you've recorded" });
  expect(within(list).getByText("Savings move")).toBeTruthy();
  expect(within(list).getByText("Card bill")).toBeTruthy();
  const undos = within(list).getAllByRole("button", { name: /Undo/ });
  expect(undos.length).toBe(1);
  fireEvent.click(undos[0]!);
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!).toMatchObject({ url: "/api/moves/undo", body: { move_id: "m1" } });
});

test("the app's own balance changes, signed", async () => {
  fakeApi({ "/api/moves/list": [], "/api/moves/auto": auto });
  renderPage(<RecentMoves />);
  const list = await screen.findByRole("list", { name: "Balances the app updated" });
  expect(within(list).getByText("−₹15,000")).toBeTruthy();
  expect(within(list).getByText("+₹2,00,000")).toBeTruthy();
  expect(within(list).getByText("5 Dec · HDFC")).toBeTruthy();
});

test("auto-update off: no balance changes are listed", async () => {
  fakeApi({ "/api/moves/list": [move({})], "/api/moves/auto": { ...auto, enabled: false } });
  renderPage(<RecentMoves />);
  await screen.findByRole("list", { name: "What you've recorded" });
  expect(screen.queryByRole("list", { name: "Balances the app updated" })).toBeNull();
});

test("an undo refreshes the cards and the bills overview too (a card bill's moved figure)", async () => {
  const { undoRefreshes } = await import("./api");
  const { moneyKeys } = await import("../api");
  const { billKeys } = await import("../bills/api");
  expect(undoRefreshes).toContainEqual(moneyKeys.cards);
  expect(undoRefreshes).toContainEqual(billKeys.overview);
});
