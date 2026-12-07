import { SectionHead } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { keys, usePlannerMutation, useTransfers } from "@/hooks/usePlanner";
import { movesApi } from "@/services/api";
import type { TransferIn, TransferPurpose } from "@/services/types";
import { formatINR } from "@/utils/money";

const OPTIONS: { value: TransferPurpose; label: string }[] = [
  { value: "savings", label: "Savings" },
  { value: "card", label: "Card" },
  { value: "none", label: "Not a transfer" },
];

function shortDay(iso: string) {
  return new Date(`${iso}T00:00:00`).toLocaleDateString("en-IN", { day: "numeric", month: "short" });
}

function Row({ t }: { t: TransferIn }) {
  const set = usePlannerMutation(
    ({ purpose }: { purpose: TransferPurpose }) => movesApi.setPurpose(t.txn_id, purpose),
    [keys.transfers, keys.moves],
    { success: "Updated" },
  );
  // "mixed" (savings, then card money) has no chip of its own: neither is picked until one is chosen.
  const value = (t.purpose === "mixed" ? "" : t.purpose) as TransferPurpose;
  const split =
    t.purpose === "mixed"
      ? `${formatINR(t.savings_paise)} savings + ${formatINR(t.card_paise)} card`
      : t.tapped
        ? "matched to your tap"
        : null;
  return (
    <li className="flex flex-col gap-2 py-2.5 md:flex-row md:flex-wrap md:items-center md:justify-between md:gap-3 md:py-3">
      <div className="flex min-w-0 flex-col">
        <div className="flex items-baseline justify-between gap-3 md:justify-start">
          <span className="font-mono text-metric-md tabular-nums text-foreground">
            {formatINR(t.amount_paise)} into {t.account_name}
          </span>
          <span className="font-mono text-body-sm text-muted-foreground">{shortDay(t.occurred_on)}</span>
        </div>
        {split && <p className="m-0 text-body-sm text-muted-foreground">{split}</p>}
      </div>
      <div role="radiogroup" aria-label={`What the ${formatINR(t.amount_paise)} was for`} className="flex gap-1.5 md:gap-2">
        {OPTIONS.map((o) => (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={value === o.value}
            disabled={set.isPending}
            onClick={() => set.mutate({ purpose: o.value })}
            className={cn(
              "rounded-pill border border-separator px-2.5 py-1 text-label-sm transition-colors duration-180 ease-state md:px-3",
              value === o.value
                ? "bg-raised text-foreground hover:border-foreground"
                : "bg-card text-muted-foreground hover:text-foreground",
            )}
          >
            {o.label}
          </button>
        ))}
      </div>
    </li>
  );
}

/** Money seen arriving in the reserve that nobody has confirmed yet, and what joy guessed each was
 * for (savings first). Picking a chip confirms it, and it drops off the card. */
export function TransfersIn() {
  const { data } = useTransfers();
  const open = data?.filter((t) => !t.confirmed) ?? [];
  if (!open.length) return null;
  return (
    <section aria-labelledby="transfers-in-h" className="flex flex-col gap-3 rounded-card border border-separator bg-card p-4 md:gap-4 md:p-6">
      <SectionHead
        id="transfers-in-h"
        title={`Money moved to ${open[0].account_name}`}
        note={<span className="font-mono tabular-nums">{open.length} {open.length === 1 ? "transfer" : "transfers"} · classify</span>}
      />
      <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {open.slice(0, 5).map((t) => (
          <Row key={t.txn_id} t={t} />
        ))}
      </ul>
    </section>
  );
}
