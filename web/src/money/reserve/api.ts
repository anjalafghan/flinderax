// The reserve's cards on Accounts: spare money and its plan, credits into the reserve to name, and
// the moves (yours and the app's own balance changes). Writes go through `useWrite`.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { AutoPostingsOut, SurplusOut, Transfer } from "@/services/generated";
import { moneyKeys, useWrite } from "../api";
import { billKeys } from "../bills/api";

export const reserveKeys = {
  surplus: ["surplus"] as const,
  transfers: ["transfers"] as const,
  auto: ["moves", "auto"] as const,
};

export const useSurplus = () => useQuery({ queryKey: reserveKeys.surplus, queryFn: () => api.get<SurplusOut>("/api/plan/surplus").then((r) => r.data) });
export const useTransfers = () =>
  useQuery({ queryKey: reserveKeys.transfers, queryFn: () => api.get<Transfer[]>("/api/moves/transfers?days=60").then((r) => r.data) });
export const useAutoPostings = () =>
  useQuery({ queryKey: reserveKeys.auto, queryFn: () => api.get<AutoPostingsOut>("/api/moves/auto").then((r) => r.data) });

export type Purpose = "savings" | "card" | "none";

export const useApplySpare = () => useWrite<{ spare_paise: number }, SurplusOut>("/api/plan/spare/apply", [reserveKeys.surplus]);
export const useSetPurpose = () =>
  useWrite<{ txn_id: string; purpose: Purpose }, Transfer>("/api/moves/purpose", [reserveKeys.transfers, reserveKeys.surplus, moneyKeys.accounts]);
/** An undone card bill move changes the card's moved figure and the Bills overview's covered line. */
export const undoRefreshes = [reserveKeys.transfers, reserveKeys.surplus, moneyKeys.accounts, moneyKeys.cards, billKeys.overview] as const;
export const useUndoMove = () => useWrite<{ move_id: string }>("/api/moves/undo", undoRefreshes);
