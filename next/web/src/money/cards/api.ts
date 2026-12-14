// The Cards pages' reads and writes (next's existing card routes). Writes go through the
// Money place's `useWrite` (an Idempotency-Key per submit; the plan refreshes after), and refresh
// every card query too: they all sit under `moneyKeys.cards`.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { CardBreakdownOut, CardDetail, HistoryOut, SnapshotOut, SnapshotPayload } from "@/services/generated";
import { moneyKeys, useWrite } from "@/money/api";
import { formatPaiseFixed } from "@/utils/money";

export { useCards } from "@/money/api";

const cardKey = (id: string, part: string) => [...moneyKeys.cards, id, part] as const;

export const useCard = (id: string) =>
  useQuery({ queryKey: cardKey(id, "detail"), queryFn: () => api.post<CardDetail>("/api/card/get_card", { card_id: id }).then((r) => r.data) });
export const useBreakdown = (id: string) =>
  useQuery({ queryKey: cardKey(id, "breakdown"), queryFn: () => api.post<CardBreakdownOut>("/api/card/breakdown", { card_id: id }).then((r) => r.data) });
export const useHistory = (id: string) =>
  useQuery({ queryKey: cardKey(id, "history"), queryFn: () => api.post<HistoryOut>("/api/card/history", { card_id: id }).then((r) => r.data) });

/**
 * The bank app's figures as typed: rupees as text (`total_due`, `outstanding`, `unbilled_*`), turned
 * into paise by the server (`validate::paise_from_text`, F-I5). A blank optional figure is left out.
 */
export const useRecordSnapshot = () => useWrite<SnapshotPayload, SnapshotOut>("/api/card/snapshot", [moneyKeys.cards]);
/** Deletes one figure (the server refuses the only one, the starting one and this period's base with 422). */
export const useDeleteFigure = () =>
  useWrite<{ card_id: string; transaction_id: string }>("/api/card/delete_transaction", [moneyKeys.cards]);

/** "today", "yesterday", "3 days ago", or the day ("2 Oct") from a week back, by the local day. */
export function readWhen(rfc3339: string, now: Date = new Date()): string {
  const at = new Date(rfc3339);
  const day = (d: Date) => Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86_400_000;
  const days = day(now) - day(at);
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 7) return `${days} days ago`;
  return at.toLocaleDateString("en-IN", { day: "numeric", month: "short" });
}

/** "+₹500.00" / "−₹100.00": a card's change since its figure before. */
export function delta(paise: number): string {
  return `${paise < 0 ? "−" : "+"}${formatPaiseFixed(Math.abs(paise))}`;
}
