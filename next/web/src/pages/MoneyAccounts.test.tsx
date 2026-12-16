import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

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
});
