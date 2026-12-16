// One card bill, split (S6-R1): what is due, what is already held for it in the account that pays
// the card (the EMI part, which came with the savings at payday, or from savings in a paused month,
// and the payments and envelopes the card paid), and the card spending still to move there before
// the due date. Opened from the card's "Move ₹X" line in "Do this". The figures are the engine's
// (`CardOut.bill_split`); nothing is worked out here.
import { useAccounts } from "@/money/api";
import { Retry } from "@/components/ui/retry";
import { inr, shortDate } from "../format";
import { Sheet } from "../wants/Sheet";
import { useBreakdown } from "./api";

export function BillSheet({ cardId, onClose }: { cardId: string; onClose: () => void }) {
  const b = useBreakdown(cardId);
  const accounts = useAccounts();
  const name = b.data?.name ?? "Card";
  const home = accounts.data?.find((a) => a.account_id === b.data?.pay_from_account_id)?.name ?? "the account that pays it";
  const split = b.data?.bill_split ?? null;
  return (
    <Sheet title={`${name} bill`} onClose={onClose}>
      {b.isError ? (
        <Retry message="The bill didn't load." onRetry={() => void b.refetch()} />
      ) : !b.data ? (
        <p className="m-0 text-body-sm text-muted-foreground">Loading…</p>
      ) : !split ? (
        <p className="m-0 text-body-md text-muted-foreground">Set the card's statement and due days to split this bill into its EMI part and card spending.</p>
      ) : (
        <div className="flex flex-col gap-3">
          <ul aria-label="The bill" className="m-0 flex list-none flex-col gap-1.5 p-0">
            {(
              [
                ["Total due", split.total_due_paise],
                [`EMI part, already in ${home}`, split.emi_paise],
                [`EMI part, from savings in ${home} this month`, split.emi_from_savings_paise],
                [`Paid on the card, already in ${home}`, split.payments_held_paise],
                ["Card spending, to move", split.card_spending_paise],
                ["Already moved", split.already_moved_paise],
              ] as const
            )
              // A part that is nothing is left out (the total always shows).
              .filter(([label, paise], i) => i === 0 || paise > 0 || label === "Card spending, to move")
              .map(([label, paise]) => (
              <li key={label} className="flex items-baseline justify-between gap-3 text-body-md">
                <span className="text-muted-foreground">{label}</span>
                <span className="font-mono tabular-nums text-foreground">{inr(paise)}</span>
              </li>
            ))}
          </ul>
          <p className="m-0 text-body-sm text-foreground">Due {shortDate(split.due_date)}</p>
          <p className="m-0 text-body-sm text-muted-foreground">
            Still to move: <span className="font-mono tabular-nums text-foreground">{inr(split.to_move_paise)}</span>. The card spending came out of your wants already.
          </p>
        </div>
      )}
    </Sheet>
  );
}
