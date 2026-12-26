import { statementDifference } from "./statement";
import { Link } from "react-router-dom";
import type { CardOut, LedgerAction } from "@/services/generated";
import { inr, shortDate } from "../format";
import { Sheet } from "@/components/ui/sheet";

/** The action and its explanation use the same plan, even for a bill still building up. */
export function BillSheet({ card, ledger, home, onClose }: {
  card: CardOut;
  ledger: LedgerAction;
  home: string;
  onClose: () => void;
}) {
  const split = card.bill_split;
  const difference = statementDifference(card);
  const current = split?.to_move_paise ?? 0;
  const next = current ? ledger.parts?.[1]?.amount_paise ?? 0 : ledger.amount_paise;
  return (
    <Sheet title={`${card.name} bill`} onClose={onClose}>
      {current > 0 && split && (
        <div>
          <h3 className="text-card-title">{card.evidence?.projected_due ? "Projected bill" : "Current bill"} · Due {shortDate(split.due_date)}</h3>
          <ul aria-label="Current bill" className="mt-2 flex flex-col gap-2">
            {([
              ["Total due", split.total_due_paise],
              [`EMI already in ${home}`, split.emi_paise],
              ["EMI from savings", split.emi_from_savings_paise],
              [`Other payments covered in ${home}`, split.payments_held_paise],
              ["Card spending", split.card_spending_paise],
              ["Already moved", split.already_moved_paise],
              ["Still to set aside", current],
            ] as const).filter(([, value]) => value > 0).map(([label, value]) => (
              <li key={label} className="flex items-baseline justify-between gap-3 text-body-md">
                <span className="text-muted-foreground">{label}</span>
                <span className="font-mono tabular-nums">{inr(value)}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {next > 0 && (
        <div className="flex flex-col gap-2 text-body-md">
          <h3 className="text-card-title">Next bill{card.next_due_date && ` · Due ${shortDate(card.next_due_date)}`}</h3>
          <p className="flex justify-between gap-2">Estimated bill <span>{inr(card.next_bill_est_paise)}</span></p>
          {card.next_bill_est_paise > next && (
            <p className="flex justify-between gap-2">Already covered <span>−{inr(card.next_bill_est_paise - next)}</span></p>
          )}
          <p className="flex justify-between gap-2 border-t border-separator pt-2">Still to set aside <strong>{inr(next)}</strong></p>
          {card.spent_this_period_paise != null && (
            <p className="text-muted-foreground">You spent {inr(card.spent_this_period_paise)} since payday. The bill follows your card’s statement dates.</p>
          )}
        </div>
      )}
      {difference > 0 && (
        <p className="text-body-md text-accent-amber">Check your statement. Unbilled purchases differ from the estimate before instalments by {inr(difference)}.</p>
      )}
      <Link to={`/money/cards/${card.card_id}`} className="flex min-h-11 items-center text-body-md font-semibold">Check card details ↗</Link>
    </Sheet>
  );
}
