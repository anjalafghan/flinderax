import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";
import { Route, Routes, useLocation } from "react-router-dom";

import { plan as base } from "@/money/pots/testData";
import type { Plan, QuestionView } from "@/services/generated";
import { mockApi, renderPage } from "@/test/page";
import MoneyPage from "./Money";

afterEach(cleanup);

// The page reads more of the plan than the Hero fixture carries.
const plan = {
  ...base,
  order: [],
  actions: [],
  upcoming: [],
  budget: { goals: [] },
  in_hand: { free_paise: 500_000, in_hand_paise: 900_000, held: [], short_paise: 0 },
  per_week: { paise: 100_000 },
  period: { ...base.period, days_left: 12, until: "2026-12-30" },
} as unknown as Plan;

const question = {
  txn_id: "t1", account_id: "kotak", account_name: "Kotak", on: "2026-12-08", merchant: "Merchant A", amount_paise: 238_000,
  answered_paise: 0, due_paise: 238_000, free_before_paise: 0, took_goal_money_paise: 0, draws: [], before_answers: [],
  text: "₹2,380 left Kotak on 8 Dec. What was it?", parts: [], reopened: false, category: "uncategorized",
  choices: { kinds: ["want"], want_goals: [], need_goals: [], bills: [], spending_account: "HDFC", split: true },
  picker: [], guess: "savings", start: [], said: [],
} as unknown as QuestionView;

const inbox = { count: 1, items: [{ alert_id: "a1", text: "Your a/c XX12 is debited for Rs 300", source: "sms", received_at: "2026-12-12T06:00:00Z" }], by_bank: [] };

function Where() {
  const l = useLocation();
  return <p>at {l.pathname}{l.hash}</p>;
}

describe("Money, Overview", () => {
  test("the questions and the unread texts are sections of the page; the accounts and budget are not", async () => {
    mockApi({ "/api/dashboard/summary": plan, "/api/money/questions": [question], "/api/ingest/unrecognized": inbox });
    const { container } = renderPage(<MoneyPage />);
    await screen.findByText("Merchant A", { exact: false });
    expect(container.querySelector("#questions")).not.toBeNull();
    expect(container.querySelector("#texts")).not.toBeNull();
    expect(container.querySelector("[id^='account-']")).toBeNull();
    expect(screen.queryByRole("heading", { name: "Bills" })).toBeNull();
  });

  test("/money#account-x goes to Accounts with the same hash", async () => {
    mockApi({ "/api/dashboard/summary": plan });
    renderPage(
      <Routes>
        <Route path="/money" element={<MoneyPage />} />
        <Route path="/money/accounts" element={<Where />} />
      </Routes>,
      { path: "/money#account-kotak" },
    );
    expect(await screen.findByText("at /money/accounts#account-kotak")).toBeTruthy();
  });
});
