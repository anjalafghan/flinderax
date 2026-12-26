// The daily flows' reads and writes: "I moved ₹X" and its undo, a pasted bank text, and the texts
// joy couldn't read. Every write sends an Idempotency-Key and, once it lands, refreshes the plan,
// the moves and the transactions (and what else it changes).
import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { useKeyedWrite } from "@/hooks/useKeyedWrite";
import api from "@/services/api";
import type { Inbox, InboxItem, IngestResult, LedgerAction, MoveId, ParsePayload, RecordMove, ReserveOffer } from "@/services/generated";
import { moneyKeys } from "../api";
import { txnKeys } from "../transactions/api";

export type { Inbox, InboxItem, ParsePayload, RecordMove };
/** `POST /api/ingest/parse`'s answer (the server's `IngestResult`). */
export type ParseResult = IngestResult;

export const dailyKeys = { unread: ["ingest", "unrecognized"] as const };

/** Everything one of these writes can change: the plan and what feeds it. */
const REFRESHED = [moneyKeys.plan, moneyKeys.questions, moneyKeys.moves, moneyKeys.wants, moneyKeys.accounts, txnKeys.all, dailyKeys.unread, moneyKeys.cards, ["today"], ["goals"]] as const;
const refresh = (qc: QueryClient) => Promise.all(REFRESHED.map((queryKey) => qc.invalidateQueries({ queryKey })));

const post = <R>(url: string, body: unknown, key: string) => api.post<R>(url, body, { headers: { "Idempotency-Key": key } }).then((r) => r.data);

/** The app's keyed save, refreshing everything a daily write can change. `run` may send several requests under its key. */
function useStickyWrite<T, R>(run: (body: T, key: string) => Promise<R>) {
  const qc = useQueryClient();
  const { send, ...w } = useKeyedWrite<T, R>(run, { refresh: () => refresh(qc) });
  return {
    ...w,
    submit: (body: T, onSuccess?: (data: R) => void, onError?: (err: Error) => void) =>
      void send(body)?.then(
        (data) => onSuccess?.(data),
        (err: Error) => onError?.(err),
      ),
  };
}

export function useCover() {
  return useStickyWrite<{ offer: ReserveOffer; amount: string | null }, MoveId>((body, key) => post("/api/money/cover", body, key));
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
  return useStickyWrite<{ mode: MoveMode; parts: TapPart[]; dateOffset?: boolean }, string[]>(async ({ mode, parts, dateOffset }, key) => {
    if (ledger.kind === "take_back") {
      await post("/api/wants/take-back/moved", { take_back_id: ledger.key }, key);
      return [];
    }
    const ids: string[] = [];
    for (const [i, part] of parts.entries()) {
      const body: RecordMove = {
        ...(dateOffset ? {date_offset:true} : {}),
        kind: ledger.kind,
        key: part.key,
        amount_paise: part.amount_paise,
        mode,
        from_account_id: ledger.from_account_id ?? undefined,
        to_account_id: ledger.to_account_id ?? undefined,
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
  ledger.parts?.length ? ledger.parts : [{ key: ledger.key, amount_paise: ledger.amount_paise }];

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
