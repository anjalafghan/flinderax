// The Transactions page's reads and writes. Writes go through the Money place's `useWrite` (one
// Idempotency-Key per submit, the plan refreshed after), and refresh the month's list and the
// accounts too: a hand entry moves a cash balance.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { Created, CreateTxn, TxnId, TxnRow, UpdateResult, UpdateTxn } from "@/services/generated";
import { moneyKeys, useWrite } from "../api";

export const txnKeys = {
  all: ["transactions"] as const,
  month: (month: string) => ["transactions", month] as const,
};

export const useTxns = (month: string) =>
  useQuery({
    queryKey: txnKeys.month(month),
    queryFn: () => api.get<TxnRow[]>(`/api/ingest/transactions?month=${month}`).then((r) => r.data),
  });

const refreshed = [txnKeys.all, moneyKeys.accounts, moneyKeys.groups] as const;

export const useUpdateTxn = () => useWrite<UpdateTxn, UpdateResult>("/api/ingest/transactions/update", refreshed);
export const useCreateTxn = () => useWrite<CreateTxn, Created>("/api/ingest/transactions/create", refreshed);
export const useDeleteTxn = () => useWrite<TxnId>("/api/ingest/transactions/delete", refreshed);

/** Today in India as "YYYY-MM-DD": the server's day (it runs at +05:30). */
export const todayIst = () => new Date(Date.now() + 5.5 * 3600_000).toISOString().slice(0, 10);

/** "2026-11" moved by `by` months. */
export function shiftMonth(month: string, by: number): string {
  const [y, m] = month.split("-").map(Number);
  const i = y! * 12 + (m! - 1) + by;
  return `${Math.floor(i / 12)}-${String((i % 12) + 1).padStart(2, "0")}`;
}

/** Which kind of row it is, as its chip says (preflight M13: a statement is `on_statement`). */
export function sourceLabel(t: Pick<TxnRow, "source" | "on_statement">): string {
  if (t.source === "manual") return "By hand";
  if (t.on_statement) return "Statement";
  if (t.source === "paste") return "Pasted";
  return "Bank text";
}

/** A row's payee, as the page names it. */
export const payeeOf = (t: Pick<TxnRow, "merchant">) => t.merchant?.trim() || "Unknown payee";

// Payees with untagged spending, and the bulk re-file. The server's shapes (rules/payees.rs) are not
// in generated.ts, so they are typed here.
export type PayeeRow = {
  payee: string;
  count: number;
  paise: number;
  last_on: string;
  share_bps: number;
  suggestion: string | null;
  sample: string;
};
export type PayeeList = { total_uncategorized_paise: number; covered_paise: number; payees: PayeeRow[] };
export type CategorizePayee = { payee: string; category: string; remember?: boolean };

export const payeeKeys = { all: ["ingest", "payees"] as const };

export const usePayees = () =>
  useQuery({
    queryKey: payeeKeys.all,
    queryFn: () => api.get<PayeeList>("/api/ingest/payees?status=uncategorized").then((r) => r.data),
  });

export const useCategorizePayee = () =>
  useWrite<CategorizePayee, { updated: number }>("/api/ingest/payees/categorize", [...refreshed, payeeKeys.all]);

/** Re-runs the import's categories on the statement rows. */
export const useRecategorize = () => useWrite<Record<string, never>, { status: boolean; recategorized: number }>("/api/ingest/recategorize", [...refreshed, payeeKeys.all]);
