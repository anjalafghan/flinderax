import type { CardOut } from "@/services/generated";
import { inr, shortDate } from "../format";

export function CardMath({ card }: { card: CardOut }) {
  const e = card.evidence;
  if (!e) return null;
  const loan = e.principal_paise;
  const outsideLoan = e.outstanding_paise === null ? null : Math.max(0, e.outstanding_paise - loan);
  const unbilled = e.unbilled_paise;
  const cumulative = unbilled !== null && (e.credits_paise ?? 0) > unbilled && outsideLoan !== null && outsideLoan > card.due_now_paise;
  return (
    <div className="flex flex-col gap-2 py-2 text-body-sm tabular-nums">
      <p>
        {e.transaction_count > 0 ? (
          <>
            Period purchases {inr(e.purchases_paise)} − refunds {inr(e.refunds_paise)} = <b>{inr(card.spent_this_period_paise ?? 0)}</b>
          </>
        ) : card.spent_this_period_paise === null ? (
          "No spending records yet."
        ) : (
          <>Snapshot estimate · {inr(card.spent_this_period_paise)}. No purchase or refund rows this period.</>
        )}
      </p>
      {e.outstanding_paise !== null && (
        <p>
          Card outstanding{card.last_updated && " on " + shortDate(card.last_updated)} · {inr(e.outstanding_paise)}
          {loan > 0 && outsideLoan !== null && (
            <>
              {" "}
              − {inr(loan)} EMI principal = <b>{inr(outsideLoan)}</b> outside the loan
            </>
          )}
        </p>
      )}
      {cumulative && outsideLoan !== null && unbilled !== null && (
        <p className="text-accent-red">
          Needs review · {inr(unbilled)} unbilled and {inr(e.credits_paise ?? 0)} credited. The estimate uses outstanding less EMI principal and
          current dues. The {inr(Math.abs(outsideLoan - card.due_now_paise - unbilled))} difference from unbilled remains unclassified. Check opening purchases against the statement.
        </p>
      )}
      {e.installment_paise > 0 && <p>Estimated instalment · {inr(e.installment_paise)}. Verify against the next statement.</p>}
      <p>
        {e.projected_due ? "Projected due · statement needed" : "Statement due"} {inr(card.due_now_paise)} · Next estimate{" "}
        {inr(card.next_bill_est_paise)}
      </p>
      {card.to_move_paise > 0 && <p className="text-accent-red">{inr(card.to_move_paise)} still needs coverage.</p>}
    </div>
  );
}
