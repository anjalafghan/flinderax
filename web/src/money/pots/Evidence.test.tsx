import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen } from "@testing-library/react";
import type { CardOut } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
import { Evidence } from "./Evidence";
import { plan } from "./testData";

afterEach(cleanup);

test("spending stays separate from bills and only counts savings payments within the period", async () => {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, "IntersectionObserver");
  Reflect.deleteProperty(globalThis, "IntersectionObserver");
  try {
    const payment = { occurred_on: "2026-12-01", direction: "debit", category: "food", amount_paise: 413000, savings_funded: true };
    mockApi({
      "/api/ingest/transactions": [
        { ...payment, txn_id: "one" },
        { ...payment, txn_id: "outside", occurred_on: "2026-12-20" },
        { ...payment, txn_id: "purchase", card_id: "main", savings_funded: false, amount_paise: 536810, merchant: "Cafe" },
      ],
    });
    const card = {
      name: "Main Card", card_id: "main", spent_this_period_paise: 536810, to_move_paise: 823146, due_now_paise: 0,
      next_bill_est_paise: 1204646,
      evidence: { transaction_count: 1, purchases_paise: 536810, refunds_paise: 0, outstanding_paise: 1570728,
        principal_paise: 747582, unbilled_paise: 787493, credits_paise: 5824900, installment_paise: 381500 },
    } as CardOut;
    renderPage(<Evidence plan={{ ...plan, cards: [card], period: { ...plan.period, start: "2026-12-01" } }} />);
    expect(await screen.findByText("₹4,130", { selector: "strong" })).toBeTruthy();
    const row = screen.getByText("Main Card").closest("summary")!;
    expect(row.textContent).toContain("₹5,368.10");
    expect(row.textContent).not.toContain("₹8,231.46");
    expect(row.parentElement?.hasAttribute("open")).toBe(false);
    fireEvent.click(row);
    expect(screen.getByText("Cafe")).toBeTruthy();
    expect(screen.getByText(/₹356.53 difference/)).toBeTruthy();
  } finally {
    if (descriptor) Object.defineProperty(globalThis, "IntersectionObserver", descriptor);
  }
});
