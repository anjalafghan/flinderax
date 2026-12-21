import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { CalendarTargets } from "./CalendarTargets";
import { moneyKeys } from "./api";

afterEach(cleanup);

test("the forecast separates spending, paused plans and monthly changes", () => {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } });
  const row = {
    month: "2027-01", own_income_paise: 7486700, lifestyle_paise: 2246010, dates_own_paise: 1200000,
    partner_expected_paise: 600000, dates_deposit_paise: 200000, dates_target_paise: 1600000,
    needs_paise: 1048533, investments_paise: 2500000, card_emi_paise: 381500, treat_paise: 0,
    personal_paise: 816731, personal_gap_paise: 0, remaining_paise: 0, savings_goals_paise: 1310657,
    goals: [{ id: "1", name: "Clothes", status: "skipped", this_month_paise: 0 }],
  };
  client.setQueryData([...moneyKeys.plan, "calendar"], [
    row, { ...row, month: "2027-02", card_emi_paise: 0, savings_goals_paise: 1692157 },
  ]);
  render(<QueryClientProvider client={client}><CalendarTargets /></QueryClientProvider>);
  fireEvent.click(screen.getByText("February 2027"));
  expect(screen.getByText("-₹3,815")).toBeTruthy();
  expect(screen.getAllByText("Clothes · paused")).toHaveLength(2);
  expect(screen.getAllByText("Myself ₹8,167.31")).toHaveLength(2);
  expect(screen.getAllByText("Dates ₹16,000")).toHaveLength(2);
  client.clear();
});
