import { statementDifference } from "./statement";
import type { CardOut } from "@/services/generated";
import { inr, shortDate } from "../format";

export function CardMath({ card }: { card: CardOut }) {
  const e = card.evidence;
  if (!e) return null;
  const loan = e.principal_paise;
  const outsideLoan = e.outstanding_paise === null ? null : Math.max(0, e.outstanding_paise - loan);
  const difference = statementDifference(card);
  const row = (label: string, value: number) => (
    <div className="flex items-baseline justify-between gap-3">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="shrink-0">{inr(value)}</dd>
    </div>
  );
  return (
    <div className="flex flex-col gap-2 rounded-input bg-raised p-3 text-body-sm tabular-nums">
      <dl className="flex flex-col gap-2">
        {e.transaction_count > 0 ? (
          <>
            {row("Purchases", e.purchases_paise)}
            {e.refunds_paise > 0 && row("Refunds", -e.refunds_paise)}
            {e.refunds_paise > 0 && card.spent_this_period_paise !== null && row("Spent this period", card.spent_this_period_paise)}
          </>
        ) : card.spent_this_period_paise !== null && row("Estimated from balance", card.spent_this_period_paise)}
        {e.outstanding_paise !== null && row("Outstanding" + (card.last_updated ? " · " + shortDate(card.last_updated) : ""), e.outstanding_paise)}
        {loan > 0 && outsideLoan !== null && (
          <>
            {row("EMI principal", loan)}
            {row("Outside the loan", outsideLoan)}
          </>
        )}
        {e.recent_paise !== undefined && row(e.outstanding_paise === null ? "Estimated from recent activity" : "Activity since balance update", e.recent_paise)}
        {row(e.projected_due ? "Projected bill" : "Statement due", card.due_now_paise)}
        {row("Next bill estimate", card.next_bill_est_paise)}
        {card.to_move_paise > 0 && row("Still to set aside", card.to_move_paise)}
      </dl>
      {e.projected_due && <p>Check the statement to confirm the bill.</p>}
      {difference > 0 && (
        <details>
          <summary className="min-h-11 cursor-pointer py-3 text-accent-amber">Check the statement · {inr(difference)} difference</summary>
          <dl className="flex flex-col gap-2">
            {row("Unbilled purchases", e.unbilled_paise ?? 0)}
            {row("Credits", e.credits_paise ?? 0)}
          </dl>
          <p className="mt-2">Credits exceed purchases. The estimate uses the balance after subtracting EMI principal and current dues. Check the opening purchases.</p>
        </details>
      )}
      {e.installment_paise > 0 && <p>Check the estimated {inr(e.installment_paise)} instalment on your next statement.</p>}
    </div>
  );
}
