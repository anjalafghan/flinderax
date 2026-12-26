// The Wants section's reads and writes (Stage 3). Every write goes through the Money place's
// `useWrite`: an Idempotency-Key made once per submit (a retry after no signal sends the same key)
// and, once it lands, a refresh of the wants, the plan, the questions and the moves: an envelope
// action changes the budget, a take back's tap is a move and can settle a question, and "Bought"
// from Kotak answers one.
import { useMutation, useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { AffordAnswer, AffordApply, AffordBody, EnvelopeOut, PaidFrom, TakeBackPreview, WantsDone, WantsOut } from "@/services/generated";
import { moneyKeys, useWrite } from "../api";

export const wantsKey = moneyKeys.wants;

export const useWants = () => useQuery({ queryKey: wantsKey, queryFn: () => api.get<WantsOut>("/api/wants").then((r) => r.data) });

/** A want write through the Money place's `useWrite`, so its follow-up still runs once the sheet has gone. */
function useWantWrite<T>(url: string) {
  const w = useWrite<T, WantsDone>(url, [["goals"]]);
  return {
    isPending: w.isPending,
    error: w.error,
    /** What the server said it did ("Bought Want B. Move ₹2,000 from Kotak to HDFC"). */
    said: w.data?.say ?? null,
    submit: w.submit,
    twice: w.twice,
    submitAnyway: w.submitAnyway,
  };
}

export const useOrder = () => useWantWrite<{ goal_ids: string[] }>("/api/wants/order");
/** `monthly` as typed (the server reads the rupees); `monthly_paise: null` follows the date again. */
export const useMonthly = () => useWantWrite<{ goal_id: string; monthly: string } | { goal_id: string; monthly_paise: null }>("/api/wants/monthly");
export const usePause = () => useWantWrite<{ goal_id: string }>("/api/wants/pause");
export const useResume = () => useWantWrite<{ goal_id: string }>("/api/wants/resume");
export const useTakeBack = () =>
  useWantWrite<{ goal_id: string; amount: string; to_spending: boolean; expect_saved_paise: number }>("/api/wants/take-back");
export const useCancelTakeBack = () => useWantWrite<{ take_back_id: string }>("/api/wants/take-back/cancel");
export const useMovedBack = () => useWantWrite<{ take_back_id: string }>("/api/wants/take-back/moved");
/** From the spending account the price goes as typed; from Kotak it is the withdrawal's own figure. */
export const useBought = () =>
  useWantWrite<{ goal_id: string; price: string; paid_from: PaidFrom } | { goal_id: string; price_paise: number; paid_from: PaidFrom }>("/api/wants/bought");
export const useAffordApply = () => useWantWrite<AffordApply>("/api/wants/afford/apply");

/** The take back's confirmation, for the amount as typed; writes nothing. */
export const useTakeBackPreview = (goalId: string, amount: string) =>
  useQuery({
    queryKey: [...wantsKey, "preview", goalId, amount],
    queryFn: () => api.post<TakeBackPreview>("/api/wants/take-back/preview", { goal_id: goalId, amount }).then((r) => r.data),
    enabled: amount.trim() !== "",
    retry: false,
  });

/** "Can I afford it?": a question, so it writes nothing (no key needed). */
export const useAfford = () =>
  useMutation({ mutationFn: (body: AffordBody) => api.post<AffordAnswer>("/api/plan/afford", body).then((r) => r.data) });

/** The ids in list order with `id` moved to `to` (an index in that order). */
export function reordered(envelopes: EnvelopeOut[], id: string, to: number): string[] {
  const ids = envelopes.map((e) => e.id).filter((x) => x !== id);
  ids.splice(Math.max(0, Math.min(to, ids.length)), 0, id);
  return ids;
}

