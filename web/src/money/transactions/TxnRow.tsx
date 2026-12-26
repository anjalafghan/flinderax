import type { TxnRow as Txn } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr } from "../format";
import { payeeName } from "../payee";
import { payeeOf } from "./api";
import { categoryLabel } from "./categories";

/**
 * One payment on one row: the payee, where it was paid from, its category and the amount. The whole row
 * is one button; the list that holds it opens the payment's form (`TxnSheet`), so the form outlives a
 * row that a refetch moves or filters away. The day is the list's heading. With `tick` the row is one to
 * choose, not to open.
 */
export function TxnRow({ t, tick, onOpen }: { t: Txn; onOpen?: (t: Txn) => void; tick?: { on: boolean; toggle: () => void } }) {
  const payee = payeeOf(t);
  const none = t.category === "uncategorized";
  const credit = t.direction === "credit";
  const amount = (
    <span className="min-w-16 text-right font-mono text-metric-md tabular-nums text-foreground">
      {credit ? "+" : "−"}
      {inr(t.amount_paise)}
    </span>
  );
  if (tick)
    return (
      <li aria-label={payee} className="border-b border-separator last:border-b-0">
        <label className="grid min-h-14 cursor-pointer grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-x-3 py-1.5">
          <input type="checkbox" className="h-5 w-5 accent-foreground" checked={tick.on} onChange={tick.toggle} aria-label={`Choose ${payee}, ${inr(t.amount_paise)}`} />
          <span className="flex min-w-0 flex-col">
            <span className="truncate text-label-md text-foreground">{payeeName(payee)}</span>
            <span className="truncate text-body-sm text-muted-foreground">{none ? "No category" : categoryLabel(t.category)}</span>
          </span>
          {amount}
        </label>
      </li>
    );
  return (
    <li aria-label={payee} className="border-b border-separator last:border-b-0">
      <button
        type="button"
        aria-haspopup="dialog"
        aria-label={`${payeeName(payee)}, ${credit ? "+" : ""}${inr(t.amount_paise)}, ${none ? "No category" : categoryLabel(t.category)}`}
        onClick={() => onOpen?.(t)}
        className="grid min-h-14 w-full grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-3 py-1.5 text-left hover:bg-raised"
      >
        <span className="flex min-w-0 flex-col">
          <span className="truncate text-label-md text-foreground" title={payee}>{payeeName(payee)}</span>
          <span className="truncate text-body-sm text-muted-foreground">{[t.source_name, t.note].filter(Boolean).join(" · ")}</span>
        </span>
        <span className={cn("max-w-28 truncate rounded-pill border px-2.5 py-1 text-label-sm text-foreground sm:max-w-44", none ? "border-accent-amber" : "border-separator")}>
          {none ? "Choose" : categoryLabel(t.category)}
        </span>
        {amount}
      </button>
    </li>
  );
}
