// The Bills section's reads and writes: the server's figures for the next 30 days and the repeating
// payments it spotted. Writes go through the Money place's `useWrite` (one Idempotency-Key per submit).
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { BillsOverview, IdOut, PutOffOut, Suggestions } from "@/services/generated";
import { useWrite } from "../api";
import { commitmentKeys } from "../fixed/api";

export const billKeys = {
  suggestions: ["bills", "suggestions"] as const,
  overview: ["bills", "overview"] as const,
};

export const useSuggestions = () =>
  useQuery({ queryKey: billKeys.suggestions, queryFn: () => api.get<Suggestions>("/api/bills/suggestions").then((r) => r.data) });

const refreshed = [billKeys.suggestions, billKeys.overview, commitmentKeys.all] as const;

type MerchantBody = { merchant: string };

export const useAddSuggestion = () => useWrite<MerchantBody, IdOut>("/api/bills/suggestions/add", refreshed);
export const useDismissSuggestion = () => useWrite<MerchantBody>("/api/bills/suggestions/dismiss", refreshed);
export const useRestoreSuggestions = () => useWrite<Record<string, never>>("/api/bills/suggestions/restore", refreshed);

export const useBillsOverview = () =>
  useQuery({ queryKey: billKeys.overview, queryFn: () => api.get<BillsOverview>("/api/bills/overview").then((r) => r.data) });

export const usePutOffBill = () => useWrite<{ id: string }, PutOffOut>("/api/plan/commitment/put-off", refreshed);
