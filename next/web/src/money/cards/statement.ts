import type { CardOut } from "@/services/generated";

// When credits exceed unbilled purchases the plan falls back to the balance outside the loan.
// Show the discrepancy for review, never add it to the bill or the transfer.
export function statementDifference(card: CardOut) {
  const e = card.evidence;
  if (!e || e.outstanding_paise === null || e.unbilled_paise === null || (e.credits_paise ?? 0) <= e.unbilled_paise) return 0;
  const estimated = e.outstanding_paise - e.principal_paise - card.due_now_paise;
  return estimated > 0 ? Math.abs(estimated - e.unbilled_paise) : 0;
}
