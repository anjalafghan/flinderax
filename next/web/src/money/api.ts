// The Money place's reads and writes. Every write sends an Idempotency-Key and, once it lands,
// refreshes the plan and the questions (the two are one engine run apart).
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import api from "@/services/api";
import type { AnswerPart, MoveRow, Plan, QuestionView } from "@/services/generated";

export const moneyKeys = {
  plan: ["plan"] as const,
  questions: ["questions"] as const,
  moves: ["moves"] as const,
};

const keyed = () => ({ headers: { "Idempotency-Key": crypto.randomUUID() } });

export const getPlan = () => api.get<Plan>("/api/dashboard/summary").then((r) => r.data);
export const getQuestions = () => api.get<QuestionView[]>("/api/money/questions").then((r) => r.data);
export const getMoves = () => api.get<MoveRow[]>("/api/moves/list").then((r) => r.data);

export const usePlan = () => useQuery({ queryKey: moneyKeys.plan, queryFn: getPlan });
export const useQuestions = () => useQuery({ queryKey: moneyKeys.questions, queryFn: getQuestions });
export const useMoves = () => useQuery({ queryKey: moneyKeys.moves, queryFn: getMoves });

/** What of each account's "I moved" taps the bank has not shown yet (S2-R20), by destination. */
export function unseenByAccount(moves: MoveRow[] | undefined): Record<string, number> {
  const out: Record<string, number> = {};
  for (const m of moves ?? []) {
    if (m.unseen_paise > 0 && m.to_account_id) out[m.to_account_id] = (out[m.to_account_id] ?? 0) + m.unseen_paise;
  }
  return out;
}

/** A write that refreshes the plan, the questions and the moves when it is done. */
function useWrite<T>(send: (body: T) => Promise<unknown>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: send,
    onSettled: () =>
      Promise.all([
        qc.invalidateQueries({ queryKey: moneyKeys.plan }),
        qc.invalidateQueries({ queryKey: moneyKeys.questions }),
        qc.invalidateQueries({ queryKey: moneyKeys.moves }),
      ]),
  });
}

export const useAnswer = () =>
  useWrite((b: { txn_id: string; parts: AnswerPart[] }) => api.post("/api/money/questions/answer", b, keyed()));

export const useClearAnswer = () =>
  useWrite((b: { txn_id: string }) => api.post("/api/money/questions/clear", b, keyed()));

export const useSetBalance = () =>
  useWrite((b: { account_id: string; balance: string }) => api.post("/api/account/update_balance", b, keyed()));
