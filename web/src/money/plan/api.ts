// Income and the money settings (the server's income and settings routes,
// borrow B3). Every write goes through the Money place's `useWrite`: one Idempotency-Key per
// submit, and once it lands the plan (and this page's lists) are read again.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { IdOut, IncomeOut, IncomePayload, PlanSettings, SettingsBody } from "@/services/generated";
import type { Sendable } from "@/utils/sendable";
import { useWrite } from "../api";

export const planPageKeys = {
  incomes: ["plan-page", "incomes"] as const,
  settings: ["plan-page", "settings"] as const,
};

export const useIncomes = () =>
  useQuery({ queryKey: planPageKeys.incomes, queryFn: () => api.get<IncomeOut[]>("/api/plan/income/list").then((r) => r.data) });
export const useSettings = () =>
  useQuery({ queryKey: planPageKeys.settings, queryFn: () => api.get<PlanSettings>("/api/plan/settings/get").then((r) => r.data) });

/** The server's `IncomePayload`: `income_id` only on update. */
export type IncomeBody = Sendable<IncomePayload>;

export const useCreateIncome = () => useWrite<IncomeBody, IdOut>("/api/plan/income/create", [planPageKeys.incomes]);
export const useUpdateIncome = () => useWrite<IncomeBody>("/api/plan/income/update", [planPageKeys.incomes]);
export const useDeleteIncome = () => useWrite<{ id: string }>("/api/plan/income/delete", [planPageKeys.incomes]);
export const useSaveSettings = () => useWrite<SettingsBody>("/api/plan/settings/update", [planPageKeys.settings]);
export const useResetSettings = () => useWrite<Record<string, never>>("/api/plan/settings/reset", [planPageKeys.settings]);

/**
 * The label of every field `GET /api/plan/settings/get` answers with. The spending amount and its
 * share of income are one box (an amount or a percentage), so they share a label.
 */
export const SETTING_LABELS: Record<keyof PlanSettings, string> = {
  spending_paise: "Spending each month",
  spending_bps: "Spending each month",
  allocation_day: "Savings move by day",
  savings_floor_paise: "Savings floor",
  recovery_months: "Pay an overspend back over (months)",
  week_start: "Weeks start on",
  verified_income_only: "Only count salary when received",
  calendar_months: "Months start on the 1st",
  auto_post: "Update balances on payday and payment dates",
  green_per_week_paise: "A good week leaves at least",
  pays_next_month_from_day: "Pay from this day on is next month's",
  holder_names: "Names on your own accounts",
};
