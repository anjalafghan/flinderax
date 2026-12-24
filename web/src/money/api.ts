// The Money place's reads and writes. Every write sends an Idempotency-Key and, once it lands,
// refreshes the plan, the questions, the moves and the wants (all one engine run apart).
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";

import api, { isDuplicate } from "@/services/api";
import type {
  AccountOut,
  AnswerPartIn,
  AnswerWrite,
  CardList,
  ConfirmGroup,
  ConfirmOut,
  DuplicateAnswer,
  DuplicatePair,
  GroupsOut,
  CardPaymentBody,
  CardPaymentRef,
  MoneyInBody,
  MoveRow,
  Plan,
  QuestionView,
  SkipGroup,
  SkipOut,
  SplitTally,
  StatementResult,
  UnseenOut,
} from "@/services/generated";

export const moneyKeys = {
  plan: ["plan"] as const,
  questions: ["questions"] as const,
  moves: ["moves"] as const,
  /** The Wants section's read: an answer, a balance or a move changes it too (I2). */
  wants: ["wants"] as const,
  /** "Was this one date?": a statement can file payments as Dates, a confirm or a skip settles them. */
  groups: ["dates", "groups"] as const,
  accounts: ["accounts"] as const,
  /** What looks entered twice: any write can add or settle one. */
  duplicates: ["duplicates"] as const,
  cards: ["cards"] as const,
};

/** The Dates queries (Kept, the jar's budget) a confirm changes. */
const joyKey = ["joy"] as const;

export const getPlan = () => api.get<Plan>("/api/dashboard/summary").then((r) => r.data);
export const getQuestions = () => api.get<QuestionView[]>("/api/money/questions").then((r) => r.data);
export const getMoves = () => api.get<MoveRow[]>("/api/moves/list").then((r) => r.data);

export const usePlan = () => useQuery({ queryKey: moneyKeys.plan, queryFn: getPlan });
export const useQuestions = () => useQuery({ queryKey: moneyKeys.questions, queryFn: getQuestions });
export const useMoves = () => useQuery({ queryKey: moneyKeys.moves, queryFn: getMoves });
/** Without Dates (no jar yet) this answers 4xx: the section hides (M15), so no retry. */
export const useDateGroups = () =>
  useQuery({ queryKey: moneyKeys.groups, queryFn: () => api.get<GroupsOut>("/api/dates/groups").then((r) => r.data), retry: false });
export const useAccounts = () => useQuery({ queryKey: moneyKeys.accounts, queryFn: () => api.get<AccountOut[]>("/api/accounts").then((r) => r.data) });
export const useCards = () => useQuery({ queryKey: moneyKeys.cards, queryFn: () => api.get<CardList>("/api/card/get_all_cards").then((r) => r.data) });

/** What looks entered twice, bank rows included. */
export const useDuplicates = () =>
  useQuery({ queryKey: moneyKeys.duplicates, queryFn: () => api.get<DuplicatePair[]>("/api/money/duplicates").then((r) => r.data) });

/**
 * Each account's "I moved" money the bank has not shown yet (S2-R20), added up by the server. Under
 * the moves key, so every write that refreshes the moves refreshes it.
 */
export const useUnseen = () =>
  useQuery({ queryKey: [...moneyKeys.moves, "unseen"] as const, queryFn: () => api.get<UnseenOut>("/api/moves/unseen").then((r) => r.data) });

/**
 * The "I moved" taps into `accountId` the bank has shown part of (S2-R50): the ones "I moved less"
 * can shrink to what was shown. Nothing shown yet is an undo, not this; all shown leaves nothing.
 */
export function partlySeen(moves: MoveRow[] | undefined, accountId: string): MoveRow[] {
  return (moves ?? []).filter((m) => m.to_account_id === accountId && m.seen_paise > 0 && m.unseen_paise > 0);
}

/** A request that never reached the server (no signal): safe to send again under the same key. */
const noSignal = (count: number, err: unknown) => count < 2 && err instanceof TypeError;

/**
 * A write that refreshes the plan, the questions, the moves and the wants (and any `also` keys) when it
 * is done. Each submit gets one Idempotency-Key, made when it is submitted: a retry after no signal
 * sends the same key (the server does it once), a new submit a new key. The body may be a FormData
 * (a file upload).
 *
 * A save refused because it looks like something already here sets `twice`; `submitAnyway` sends the
 * same body again, saying both are real (`SaveAnyway` is its button).
 */
export function useWrite<T, R = unknown>(url: string, also: readonly (readonly unknown[])[] = []) {
  const qc = useQueryClient();
  const last = useRef<{ body: T; onSuccess?: (data: R) => void } | null>(null);
  const m = useMutation({
    mutationFn: ({ body, key, anyway }: { body: T; key: string; anyway: boolean }) =>
      api.post<R>(url, body, { headers: { "Idempotency-Key": key, ...(anyway ? { "X-Add-Anyway": "1" } : {}) } }).then((r) => r.data),
    retry: noSignal,
    retryDelay: 300,
    onSettled: () =>
      Promise.all([
        qc.invalidateQueries({ queryKey: moneyKeys.plan }),
        qc.invalidateQueries({ queryKey: moneyKeys.questions }),
        qc.invalidateQueries({ queryKey: moneyKeys.moves }),
        qc.invalidateQueries({ queryKey: moneyKeys.wants }),
        qc.invalidateQueries({ queryKey: moneyKeys.duplicates }),
        qc.invalidateQueries({ queryKey: ["today"] }),
        ...also.map((queryKey) => qc.invalidateQueries({ queryKey })),
      ]),
  });
  // Through the promise, so `onSuccess` still runs when the refresh has removed the asking card
  // (a mutate-level callback is dropped once its component unmounts). A failure is in `error`.
  const send = (body: T, onSuccess: ((data: R) => void) | undefined, anyway: boolean) =>
    void m.mutateAsync({ body, key: crypto.randomUUID(), anyway }).then(
      (data) => onSuccess?.(data),
      () => {},
    );
  return {
    isPending: m.isPending,
    error: m.error as Error | null,
    twice: isDuplicate(m.error),
    data: m.data,
    reset: m.reset,
    submit: (body: T, onSuccess?: (data: R) => void) => {
      last.current = { body, onSuccess };
      send(body, onSuccess, false);
    },
    submitAnyway: () => {
      if (last.current) send(last.current.body, last.current.onSuccess, true);
    },
  };
}

/** `dates`: "Dates" (O-4), spent from savings and the row filed under Dates. */
/** A picker's write, or a split whose amounts go as typed (`AnswerPartIn.amount`). */
export type AnswerBody = AnswerWrite | { txn_id: string; parts: AnswerPartIn[] };
export const useAnswer = () => useWrite<AnswerBody>("/api/money/questions/answer");
/** A split's running total for the amounts as typed (the server adds them up); writes nothing. */
export const useSplitTally = (txnId: string, amounts: string[]) =>
  useQuery({
    queryKey: [...moneyKeys.questions, "tally", txnId, amounts],
    queryFn: () => api.post<SplitTally>("/api/money/questions/split/tally", { txn_id: txnId, amounts }).then((r) => r.data),
    enabled: amounts.some((a) => a.trim() !== ""),
    placeholderData: (previous) => previous,
    retry: false,
  });
/** Money in (S7-T13): "Save it" or "Spend it" for a credit nothing explains. */
/** Which card a bill paid through a card app was for; `card_id: null` is none of them. */
export const useCardPayment = () => useWrite<CardPaymentBody>("/api/money/card_payments/answer", [moneyKeys.cards]);
export const useClearCardPayment = () => useWrite<CardPaymentRef>("/api/money/card_payments/clear", [moneyKeys.cards]);
export const useMoneyIn = () => useWrite<MoneyInBody>("/api/money/money_in/answer");
export const useClearAnswer = () => useWrite<{ txn_id: string }>("/api/money/questions/clear");
export const useSetBalance = () => useWrite<{ account_id: string; balance: string }>("/api/account/update_balance");
export const useMovedLess = () => useWrite<{ move_id: string }>("/api/moves/less");
export const useAnswerDuplicate = () => useWrite<DuplicateAnswer, DuplicatePair[]>("/api/money/duplicates/answer", [moneyKeys.groups, moneyKeys.accounts, moneyKeys.cards, ["transactions"]]);
export const useConfirmGroup = () => useWrite<ConfirmGroup, ConfirmOut>("/api/dates/groups/confirm", [moneyKeys.groups, joyKey]);
export const useSkipGroup = () => useWrite<SkipGroup, SkipOut>("/api/dates/groups/skip", [moneyKeys.groups]);
/** Multipart `file` and `account_id` or `card_id`; the server reads the file (no figure is read here). */
export const useStatementUpload = () =>
  useWrite<FormData, StatementResult>("/api/ingest/statement/upload", [moneyKeys.groups, moneyKeys.accounts, moneyKeys.cards, joyKey]);
