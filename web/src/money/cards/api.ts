import { commitmentKeys } from "../fixed/api";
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

/** A card as the form sends it (`card_id` only to update); colours are [r, g, b]. */
export type CardBody = {
  card_id?: string;
  card_name: string;
  card_bank: string;
  card_primary_color: [number, number, number];
  card_secondary_color: [number, number, number];
  last_4_digits: string | null;
  statement_day: number | null;
  due_day: number | null;
  /** Rupees as typed; left out, the card keeps its limit. */
  credit_limit?: string;
  /** Left out, the card keeps its account (and its payments theirs). */
  pay_from_account_id?: string;
};
/** A card EMI as sent: `card_id` to add, `emi_id` to update. */
export type EmiBody = {
  card_id?: string;
  emi_id?: string;
  label: string;
  /** Rupees as typed: the server turns them into paise. */
  monthly: string;
  remaining_principal: string;
  months_left: number;
};

export const useCreateCard = () => useWrite<CardBody, { card_id: string }>("/api/card/create", [moneyKeys.cards]);
export const useUpdateCard = () => useWrite<CardBody>("/api/card/update", [moneyKeys.cards]);
/** Its figures, EMIs and pending charges go with it. The server refuses (422, saying what to do) a
 * card that still pays a payment, has a bill unpaid or holds money for a purchase not billed yet. */
export const useDeleteCard = () => useWrite<{ card_id: string }>("/api/card/delete", [moneyKeys.cards]);
/** Clears the card's figures (the history) and starts again. */
export const useResetCard = () => useWrite<{ card_id: string }>("/api/card/reset", [moneyKeys.cards]);
export const useCreateEmi = () => useWrite<EmiBody>("/api/card/emi/create", [moneyKeys.cards, commitmentKeys.all]);
export const useUpdateEmi = () => useWrite<EmiBody>("/api/card/emi/update", [moneyKeys.cards, commitmentKeys.all]);
export const useDeleteEmi = () => useWrite<{ emi_id: string }>("/api/card/emi/delete", [moneyKeys.cards, commitmentKeys.all]);
export const useCreatePending = () => useWrite<{ card_id: string; label: string; amount: string }>("/api/card/pending/create", [moneyKeys.cards]);
export const useClearPending = () => useWrite<{ charge_id: string }>("/api/card/pending/clear", [moneyKeys.cards]);

/** "#rrggbb" from [r, g, b], for `<input type="color">`. */
export const toHex = (c: readonly [number, number, number]): string => `#${c.map((n) => Math.max(0, Math.min(255, n)).toString(16).padStart(2, "0")).join("")}`;
/** [r, g, b] from "#rrggbb". */
export const fromHex = (h: string): [number, number, number] => {
  const n = parseInt(h.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};
