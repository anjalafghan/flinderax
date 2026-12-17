import { ChevronLeft, ChevronRight } from "lucide-react";
import { useState } from "react";

import { Panel, PillLink, SectionHead } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import { AddTxn } from "@/money/transactions/AddTxn";
import { UncategorisedPayees } from "@/money/transactions/UncategorisedPayees";
import { TxnRow } from "@/money/transactions/TxnRow";
import { shiftMonth, useTxns } from "@/money/transactions/api";
import { todayIst } from "@/utils/day";
import { isDates } from "@/money/transactions/categories";
import { monthAndYear } from "@/money/format";
import type { TxnRow as Txn } from "@/services/generated";

const FILTERS = {
  All: { title: "Every transaction", keep: () => true, empty: "Nothing this month." },
  Uncategorised: { title: "Uncategorised", keep: (t: Txn) => t.category === "uncategorized", empty: "Nothing uncategorised this month." },
  Dates: { title: "Dates and date travel", keep: (t: Txn) => isDates(t.category), empty: "No Dates spending this month." },
} as const;
type Filter = keyof typeof FILTERS;

const stepClass =
  "inline-flex h-11 w-11 items-center md:h-9 md:w-9 justify-center rounded-pill border border-foreground bg-card text-foreground transition-colors duration-180 ease-state hover:bg-raised disabled:opacity-40";

/**
 * Money › Transactions: the month's transactions, newest first, with their notes. Fix a category (it
 * stays fixed), add a cash payment or a card entry by hand, delete one typed by hand.
 */
export default function TransactionsPage() {
  const today = todayIst();
  const thisMonth = today.slice(0, 7);
  const [month, setMonth] = useState(thisMonth);
  const [filter, setFilter] = useState<Filter>("All");
  const txns = useTxns(month);
  const shown = (txns.data ?? []).filter(FILTERS[filter].keep);
  const name = monthAndYear(month);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="m-0 text-page-title text-foreground">Transactions</h1>
        <PillLink to="/money">Back to Money</PillLink>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <button type="button" aria-label="Previous month" className={stepClass} onClick={() => setMonth(shiftMonth(month, -1))}>
            <ChevronLeft aria-hidden className="h-4 w-4" />
          </button>
          <p aria-live="polite" className="m-0 min-w-36 text-center text-label-md text-foreground">
            {name}
          </p>
          <button
            type="button"
            aria-label="Next month"
            className={stepClass}
            disabled={month >= thisMonth}
            onClick={() => setMonth(shiftMonth(month, 1))}
          >
            <ChevronRight aria-hidden className="h-4 w-4" />
          </button>
        </div>
        <div className={segBarClass} role="group" aria-label="Show">
          {(Object.keys(FILTERS) as Filter[]).map((f) => (
            <button key={f} type="button" aria-pressed={filter === f} className={segItemClass(filter === f)} onClick={() => setFilter(f)}>
              {f}
            </button>
          ))}
        </div>
      </div>
      <AddTxn />
      <section aria-labelledby="txns-h" className="flex flex-col gap-3">
        <SectionHead id="txns-h" title={FILTERS[filter].title} note={txns.data ? `${shown.length} shown` : undefined} />
        {txns.error && <Panel role="alert">{txns.error.message}</Panel>}
        {txns.data && (
          <Panel as="div" className="py-1 md:py-2">
            {shown.length === 0 ? (
              <p className="m-0 py-3 text-body-md text-muted-foreground">{FILTERS[filter].empty}</p>
            ) : (
              <ul className="m-0 list-none p-0">
                {shown.map((t) => (
                  <TxnRow key={t.txn_id} t={t} />
                ))}
              </ul>
            )}
          </Panel>
        )}
      </section>
      <UncategorisedPayees />
    </main>
  );
}
