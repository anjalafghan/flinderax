// What money is kept for, and its one colour everywhere: Today's split, and every account's bar. Colour
// is data here (docs/design.md, Charts): the greys it replaces could not be told apart.
import type { EarmarkKind, StandingKind } from "@/services/generated";

export const PURPOSE: Record<StandingKind, string> = {
  spend: "bg-good",
  bills: "bg-accent-red",
  dates: "bg-blush",
  savings: "bg-accent-blue",
  moving: "bg-accent-amber",
  later: "bg-foreground",
  locked: "bg-muted-foreground",
};

const OF: Record<EarmarkKind, StandingKind> = {
  to_move_back: "moving",
  tapped_not_seen: "moving",
  savings_to_move: "savings",
  left_to_spend: "spend",
  card_money: "bills",
  card_money_to_move: "bills",
  bill_set_aside: "bills",
  reserve_bills: "bills",
  fixed_payments: "bills",
  dates: "dates",
  need_goal: "savings",
  envelope: "savings",
  treat_jar: "savings",
  early_pay: "later",
  locked: "locked",
};
export const purposeOf = (kind: EarmarkKind) => PURPOSE[OF[kind]];

/** "34%", "<1%", or nothing for no money. */
export function share(paise: number, whole: number): string {
  if (paise <= 0 || whole <= 0) return "";
  const pct = Math.round((paise * 100) / whole);
  return pct < 1 ? "<1%" : `${pct}%`;
}
