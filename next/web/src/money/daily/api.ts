// The daily flows' reads and writes: "I moved ₹X" and its undo, a pasted bank text, and the texts
// joy couldn't read. Every write sends an Idempotency-Key and, once it lands, refreshes the plan,
// the moves and the transactions (and what else it changes).
import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useRef } from "react";

import api from "@/services/api";
import type { BalanceUpdated, LedgerAction, MoveId, TxnRow } from "@/services/generated";
import { moneyKeys } from "../api";
import { txnKeys } from "../transactions/api";

// Ruling PF-I10: these request and answer shapes have no ts-rs type yet, so they are written out
// here against the server's structs (the source of truth).

/** `RecordMove` (`next/src/http/money/moves.rs`); its old `idempotency_key` body field is not sent. */
// TODO(task8): use generated type
export type RecordMove = {
  /** `card_bill` | `allocation` */
  kind: string;
  key: string;
  amount_paise: number;
  mode: MoveMode;
  from_account_id: string | null;
  to_account_id: string | null;
};

/** `ParsePayload` (`next/src/http/ingest/mod.rs`). */
// TODO(task8): use generated type
export type ParsePayload = { text: string };

/** `IngestResult` (`next/src/http/ingest/text.rs`). */
// TODO(task8): use generated type
export type ParseResult = {
  /** created | duplicate | unrecognized */
  status: "created" | "duplicate" | "unrecognized";
  transaction: TxnRow | null;
  balance_updated: BalanceUpdated | null;
  hint: string | null;
};

/** `InboxItem` / `Inbox` (`next/src/http/ingest/mod.rs`). */
// TODO(task8): use generated type
export type InboxItem = { alert_id: string; text: string; source: string; received_at: string };
export type Inbox = { count: number; items: InboxItem[]; by_bank: { bank: string; count: number }[] };

export const dailyKeys = { unread: ["ingest", "unrecognized"] as const };

/** Everything one of these writes can change: the plan and what feeds it. */
const REFRESHED = [moneyKeys.plan, moneyKeys.questions, moneyKeys.moves, moneyKeys.wants, moneyKeys.accounts, txnKeys.all, dailyKeys.unread] as const;
const refresh = (qc: QueryClient) => Promise.all(REFRESHED.map((queryKey) => qc.invalidateQueries({ queryKey })));

/** A request that never reached the server (no signal): safe to send again under the same key. */
const noSignal = (count: number, err: unknown) => count < 2 && err instanceof TypeError;

const post = <R>(url: string, body: unknown, key: string) => api.post<R>(url, body, { headers: { "Idempotency-Key": key } }).then((r) => r.data);

/**
 * A write whose Idempotency-Key outlives a failure: a second tap of the same thing after an error
 * (or a lost answer) sends the same key, so the server does it once. A success frees the key; a
 * different body gets a new one. `run` gets the key and may send several requests under it.
 */
function useStickyWrite<T, R>(run: (body: T, key: string) => Promise<R>) {
  const qc = useQueryClient();
  const held = useRef<{ sig: string; key: string } | null>(null);
  // A second tap before React has re-rendered the button disabled still sends nothing.
  const inFlight = useRef(false);
  const m = useMutation({
    mutationFn: ({ body, key }: { body: T; key: string }) => run(body, key),
    retry: noSignal,
    retryDelay: 300,
    onSettled: () => refresh(qc),
  });
  return {
    isPending: m.isPending,
    error: m.error as Error | null,
    data: m.data,
    reset: m.reset,
    /**
     * Forget the held key: what it did has been undone, so the next tap is a new write. Without
     * this a retry after Undo would replay the undone move under its old key.
     */
    forget: () => {
      held.current = null;
      m.reset();
    },
    submit: (body: T, onSuccess?: (data: R) => void, onError?: (err: Error) => void) => {
      if (inFlight.current) return;
      inFlight.current = true;
      const sig = JSON.stringify(body);
      if (held.current?.sig !== sig) held.current = { sig, key: crypto.randomUUID() };
      void m
        .mutateAsync({ body, key: held.current.key })
        .then(
          (data) => {
            held.current = null;
            onSuccess?.(data);
          },
          (err: Error) => onError?.(err),
        )
        .finally(() => {
          inFlight.current = false;
        });
    },
  };
}

export type MoveMode = "moved" | "already_covered" | "skipped";

/** One move to record: a ledger key and one of the server's own figures, as it sent it. */
export type TapPart = { key: string; amount_paise: number };

/**
 * A tap of several moves that failed after some had landed: `landed` names them, for Undo. A
 * repeat tap sends the same keys, so the landed ones are replayed, not done twice (after Undo the
 * key is forgotten, so a repeat tap records them again).
 */
export class PartialTap extends Error {
  readonly landed: string[];
  constructor(message: string, landed: string[]) {
    super(message);
    this.landed = landed;
  }
}

/**
 * One tap on a "Do this" line: one move per part, in order, each under its own key (`<key>:<n>`
 * when there are several). The web never adds figures: a card's line names its parts (its bill and
 * its spends since), and "Already done" records the server's amount and its skippable part as two
 * moves. A take back's "I moved it" is the wants' route (the moves ledger refuses that kind).
 * Answers the moves made, for Undo.
 */
export function useLedgerTap(ledger: LedgerAction) {
  return useStickyWrite<{ mode: MoveMode; parts: TapPart[] }, string[]>(async ({ mode, parts }, key) => {
    if (ledger.kind === "take_back") {
      await post("/api/wants/take-back/moved", { take_back_id: ledger.key }, key);
      return [];
    }
    const ids: string[] = [];
    for (const [i, part] of parts.entries()) {
      const body: RecordMove = {
        kind: ledger.kind,
        key: part.key,
        amount_paise: part.amount_paise,
        mode,
        from_account_id: ledger.from_account_id,
        to_account_id: ledger.to_account_id,
      };
      let id: string;
      try {
        id = (await post<MoveId>("/api/moves/record", body, parts.length > 1 ? `${key}:${i}` : key)).move_id;
      } catch (e) {
        if (ids.length === 0) throw e;
        throw new PartialTap(`Only part was recorded: ${(e as Error).message}`, ids);
      }
      // A guard that should never fire: each part has its own key, and since T7-R2 the server's
      // double-tap check skips keyed requests. If it ever does, say so rather than show it as done.
      if (ids.includes(id)) throw new PartialTap("Only part was recorded. Reload, check the moves, then tap again.", ids);
      ids.push(id);
    }
    return ids;
  });
}

/** The moves "I moved ₹X" records: the card's parts when it names them, else the one figure. */
export const movedParts = (ledger: LedgerAction): TapPart[] =>
  ledger.parts.length > 0 ? ledger.parts : [{ key: ledger.key, amount_paise: ledger.amount_paise }];

/** "Already done": the amount and the skippable part, each a move of its own, zeros left out. */
export const alreadyDoneParts = (ledger: LedgerAction): TapPart[] =>
  [ledger.amount_paise, ledger.skippable_paise].filter((p) => p > 0).map((amount_paise) => ({ key: ledger.key, amount_paise }));

/**
 * Undo from a toast: by then the line may have gone (the plan refreshed), so this is a plain call,
 * not a hook. Newest first, each with its own key.
 */
export async function undoMoves(qc: QueryClient, moveIds: string[]) {
  try {
    for (const move_id of [...moveIds].reverse()) await post("/api/moves/undo", { move_id }, crypto.randomUUID());
  } finally {
    await refresh(qc);
  }
}

/** A pasted bank text, read by the server. */
export const useParseText = () => useStickyWrite<ParsePayload, ParseResult>((body, key) => post<ParseResult>("/api/ingest/parse", body, key));

export const useUnread = () => useQuery({ queryKey: dailyKeys.unread, queryFn: () => api.get<Inbox>("/api/ingest/unrecognized").then((r) => r.data) });

export const useDismissUnread = () =>
  useStickyWrite<{ alert_id: string }, unknown>((body, key) => post("/api/ingest/unrecognized/dismiss", body, key));
