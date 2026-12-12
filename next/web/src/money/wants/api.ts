// The Wants section's reads and writes (Stage 3). Every write sends an Idempotency-Key made once
// per submit (a retry after no signal sends the same key) and, once it lands, refreshes the wants,
// the plan, the questions and the moves: an envelope action changes the budget, a take back's tap
// is a move and can settle a question, and "Bought" from Kotak answers one.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import api from "@/services/api";
import type { AffordAnswer, AffordApply, AffordBody, PaidFrom, TakeBackPreview, WantsDone, WantsOut } from "@/services/generated";
import { moneyKeys } from "../api";

export const wantsKey = ["wants"] as const;

export const useWants = () => useQuery({ queryKey: wantsKey, queryFn: () => api.get<WantsOut>("/api/wants").then((r) => r.data) });

/** A request that never reached the server (no signal): safe to send again under the same key. */
const noSignal = (count: number, err: unknown) => count < 2 && err instanceof TypeError;

function useWantWrite<T>(url: string) {
  const qc = useQueryClient();
  const m = useMutation({
    mutationFn: ({ body, key }: { body: T; key: string }) => api.post<WantsDone>(url, body, { headers: { "Idempotency-Key": key } }).then((r) => r.data),
    retry: noSignal,
    retryDelay: 300,
    onSettled: () =>
      Promise.all([
        qc.invalidateQueries({ queryKey: wantsKey }),
        qc.invalidateQueries({ queryKey: moneyKeys.plan }),
        qc.invalidateQueries({ queryKey: moneyKeys.questions }),
        qc.invalidateQueries({ queryKey: moneyKeys.moves }),
      ]),
  });
  return {
    isPending: m.isPending,
    error: m.error as Error | null,
    /** What the server said it did ("Bought Want B. Move ₹2,000 from Kotak to HDFC"). */
    said: m.data?.say ?? null,
    submit: (body: T, onSuccess?: (done: WantsDone) => void) => m.mutate({ body, key: crypto.randomUUID() }, { onSuccess }),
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
