import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen, waitFor, within, fireEvent } from "@testing-library/react";

import { plan } from "@/money/pots/testData";
import { mockApi, renderPage } from "@/test/page";
import MoneyAccountsPage from "./MoneyAccounts";

afterEach(cleanup);

describe("Money, Accounts", () => {
  test("one bar per plan account, each with its id, and the statement import", async () => {
    mockApi({ "/api/dashboard/summary": plan, "/api/moves/list": [], "/api/wants": { envelopes: [] } });
    const { container } = renderPage(<MoneyAccountsPage />);
    expect(await screen.findByRole("heading", { name: "Accounts", level: 1 })).toBeTruthy();
    for (const a of plan.accounts) {
      expect(container.querySelectorAll(`[id="account-${a.account_id}"]`).length).toBe(1);
    }
    expect(screen.getByRole("heading", { name: /statement/i })).toBeTruthy();
  });

  test("each account's tapped-not-seen money is the server's figure, shown as it comes", async () => {
    const kotak = plan.accounts.find((a) => a.role === "reserve") ?? plan.accounts[0]!;
    mockApi({
      "/api/dashboard/summary": plan,
      "/api/moves/list": [],
      "/api/moves/unseen": { accounts: [{ account_id: kotak.account_id, unseen_paise: 400_000 }] },
      "/api/wants": { envelopes: [] },
    });
    const { container } = renderPage(<MoneyAccountsPage />);
    const bar = await waitFor(() => {
      const el = container.querySelector(`[id="account-${kotak.account_id}"]`);
      if (!el || !el.textContent?.includes("tapped, not seen yet")) throw new Error("not yet");
      return el;
    });
    expect(bar.textContent).toContain("₹4,000 tapped, not seen yet");
  });

  test("the reserve's cards: spare money, money moved in to name, recent moves", async () => {
    mockApi({
      "/api/dashboard/summary": plan,
      "/api/moves/list": [],
      "/api/wants": { envelopes: [] },
      "/api/plan/surplus": {
        reserve: { account_name: "Kotak", spare_paise: 100_000, steps: [{ kind: "goal", id: "g", due_on: null, title: "Put ₹1,000 toward Trip", amount_paise: 100_000, why: "Behind." }], kept_paise: 0 },
      },
      "/api/moves/transfers": [
        { txn_id: "c1", occurred_on: "2026-12-02", account_name: "Kotak", amount_paise: 2_000_000, purpose: "savings", savings_paise: 2_000_000, card_paise: 0, tapped: false, confirmed: false },
      ],
      "/api/moves/auto": { enabled: true, items: [{ occurs_on: "2026-12-01", label: "Salary", account_name: "HDFC", amount_paise: 100 }] },
    });
    renderPage(<MoneyAccountsPage />);
    expect(await screen.findByRole("heading", { name: "Spare money in Kotak" })).toBeTruthy();
    expect(await screen.findByRole("heading", { name: "Money moved into Kotak" })).toBeTruthy();
    expect(await screen.findByRole("heading", { name: "Recent moves" })).toBeTruthy();
  });

  test("accounts are added and edited here: a button at the top jumps to the add form", async () => {
    mockApi({ "/api/dashboard/summary": plan, "/api/moves/list": [], "/api/wants": { envelopes: [] }, "/api/accounts": [] });
    renderPage(<MoneyAccountsPage />);
    const jump = await screen.findByRole("link", { name: "Add an account" });
    expect(jump.getAttribute("href")).toBe("#new-account");
    const section = screen.getByRole("region", { name: "Add or edit an account" });
    expect(section.id).toBe("add-account");
    // The page is for reading: the form waits for the button.
    expect(within(section).queryByRole("form")).toBeNull();
    const ask = within(section).getByRole("button", { name: "Add an account" });
    expect(ask.parentElement!.id).toBe("new-account");
    fireEvent.click(ask);
    expect(within(section).getByRole("form", { name: "Add account" })).toBeTruthy();
  });
});
