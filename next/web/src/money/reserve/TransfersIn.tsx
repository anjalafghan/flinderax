import { Panel, SectionHead } from "@/components/ui/panel";
import type { Transfer } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr, shortDate } from "../format";
import { type Purpose, useSetPurpose, useTransfers } from "./api";

const OPTIONS: { value: Purpose; label: string }[] = [
  { value: "savings", label: "Savings" },
  { value: "card", label: "Card" },
  { value: "none", label: "Not mine" },
];

function Row({ t }: { t: Transfer }) {
  const set = useSetPurpose();
  // "mixed" (savings, then card money) has no chip of its own: neither is picked until one is chosen.
  const picked = t.purpose === "mixed" ? null : t.purpose;
  const split =
    t.purpose === "mixed" ? `${inr(t.savings_paise)} savings + ${inr(t.card_paise)} card` : t.tapped ? "matched to your tap" : null;
  return (
    <li className="flex flex-col gap-2 py-3 md:flex-row md:items-center md:justify-between md:gap-3">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="flex items-baseline gap-3">
          <span className="font-mono text-body-md tabular-nums text-foreground">{inr(t.amount_paise)}</span>
          <span className="font-mono text-body-sm text-muted-foreground">{shortDate(t.occurred_on)}</span>
        </span>
        {split && <span className="text-body-sm text-muted-foreground">{split}</span>}
        {set.error && <span className="text-body-sm text-accent-red">{set.error.message}</span>}
      </div>
      <div role="radiogroup" aria-label={`What the ${inr(t.amount_paise)} on ${shortDate(t.occurred_on)} was for`} className="flex gap-2">
        {OPTIONS.map((o) => (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={picked === o.value}
            disabled={set.isPending}
            onClick={() => set.submit({ txn_id: t.txn_id, purpose: o.value })}
            className={cn(
              "inline-flex min-h-11 items-center rounded-pill border px-3.5 text-label-sm transition-colors duration-180 ease-state disabled:opacity-60 md:min-h-8",
              picked === o.value ? "border-foreground bg-foreground text-background" : "border-separator bg-card text-muted-foreground hover:text-foreground",
            )}
          >
            {o.label}
          </button>
        ))}
      </div>
    </li>
  );
}

/**
 * Money seen arriving in the reserve that nobody has confirmed yet, with the server's guess picked
 * (savings first): "was this my own money?". Picking one confirms it and it leaves the card.
 */
export function TransfersIn() {
  const { data } = useTransfers();
  const open = data?.filter((t) => !t.confirmed) ?? [];
  if (open.length === 0) return null;
  return (
    <Panel aria-labelledby="transfers-in-h" className="flex flex-col gap-1">
      <SectionHead id="transfers-in-h" title={`Money moved into ${open[0]!.account_name}`} note={`${open.length} to check`} />
      <p className="m-0 text-body-sm text-muted-foreground">Was this your own money? Savings, card money, or not yours at all.</p>
      <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {open.slice(0, 8).map((t) => (
          <Row key={t.txn_id} t={t} />
        ))}
      </ul>
    </Panel>
  );
}
