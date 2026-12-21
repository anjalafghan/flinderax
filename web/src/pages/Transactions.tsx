import { ChevronLeft, ChevronRight } from "lucide-react";
import { useState } from "react";

import { Input } from "@/components/ui/input";
import { Panel, PillLink, SectionHead } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import { Select } from "@/components/ui/select";
import { AddTxn } from "@/money/transactions/AddTxn";
import { Breakdown } from "@/money/transactions/Breakdown";
import { TxnRow } from "@/money/transactions/TxnRow";
import { shiftMonth, useTxns } from "@/money/transactions/api";
import { todayIst } from "@/utils/day";
import { categoryLabel, isDates } from "@/money/transactions/categories";
import { monthAndYear } from "@/money/format";
import { paiseToInput } from "@/utils/money";
import type { TxnRow as Txn } from "@/services/generated";

const FILTERS = {
  All: { title: "Every transaction", keep: () => true, empty: "Nothing this month." },
  Uncategorised: { title: "Uncategorised", keep: (t: Txn) => t.category === "uncategorized", empty: "Nothing uncategorised this month." },
  Dates: { title: "Dates and date travel", keep: (t: Txn) => isDates(t.category), empty: "No Dates spending this month." },
} as const;
type Filter = keyof typeof FILTERS;

/**
 * Whether a row matches the search: its payee or note holds the words, or its amount starts with the
 * figure typed (with or without the rupee sign and commas).
 */
function matches(t: Txn, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  if ([t.merchant, t.note].some((x) => x?.toLowerCase().includes(q))) return true;
  const figure = q.replace(/[₹,\s]/g, "");
  return /^\d+(\.\d*)?$/.test(figure) && paiseToInput(t.amount_paise).startsWith(figure);
}

const stepClass =
  "inline-flex h-11 w-11 items-center md:h-9 md:w-9 justify-center rounded-pill border border-foreground bg-card text-foreground transition-colors duration-180 ease-state hover:bg-raised disabled:opacity-40";

/**
 * Money › Spending: this pay period's breakdown, then the month's transactions, newest first, with their notes. Fix a category (it
 * stays fixed), add a cash payment or a card entry by hand, delete one typed by hand.
 */
export default function TransactionsPage() {
  const today = todayIst();
  const thisMonth = today.slice(0, 7);
  const [month, setMonth] = useState(thisMonth);
  const [filter, setFilter] = useState<Filter>("All");
  const [query, setQuery] = useState("");
  const [account, setAccount] = useState("");
  const [category, setCategory] = useState("");
  const txns = useTxns(month);
  const rows = txns.data ?? [];
  const accounts = [...new Set(rows.map((t) => t.source_name).filter((n): n is string => !!n))].sort();
  const categories = [...new Set(rows.map((t) => t.category))].sort((a, b) => categoryLabel(a).localeCompare(categoryLabel(b)));
  const shown = rows.filter(
    (t) => FILTERS[filter].keep(t) && matches(t, query) && (!account || t.source_name === account) && (!category || t.category === category),
  );
  const name = monthAndYear(month);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="m-0 text-page-title text-foreground">Transactions</h1>
        <div className="flex flex-wrap gap-2">
          <PillLink to="/money/transactions/payees">Sort by payee</PillLink>
          <PillLink to="/money">Back to Money</PillLink>
        </div>
      </div>
      <Breakdown />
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
      <div role="search" className="flex flex-wrap items-center gap-2">
        <Input
          type="search"
          aria-label="Search payee or amount"
          placeholder="Search payee or amount"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          className="w-full min-w-48 sm:w-64"
        />
        <Select aria-label="Account or card" value={account} onChange={(e) => setAccount(e.target.value)} className="h-11 w-auto md:h-9">
          <option value="">Every account</option>
          {accounts.map((a) => (
            <option key={a} value={a}>
              {a}
            </option>
          ))}
        </Select>
        <Select aria-label="Category" value={category} onChange={(e) => setCategory(e.target.value)} className="h-11 w-auto md:h-9">
          <option value="">Every category</option>
          {categories.map((c) => (
            <option key={c} value={c}>
              {categoryLabel(c)}
            </option>
          ))}
        </Select>
      </div>
      <AddTxn />
      <section aria-labelledby="txns-h" className="flex flex-col gap-3">
        <SectionHead id="txns-h" title={FILTERS[filter].title} note={txns.data ? `${shown.length} shown` : undefined} />
        {txns.error && <Panel role="alert">{txns.error.message}</Panel>}
        {txns.data && (
          <Panel as="div" className="py-1 md:py-2">
            {shown.length === 0 ? (
              <p className="m-0 py-3 text-body-md text-muted-foreground">{query || account || category ? "Nothing matches." : FILTERS[filter].empty}</p>
            ) : (
              <ul aria-label="Transactions" className="m-0 list-none p-0">
                {shown.map((t) => (
                  <TxnRow key={t.txn_id} t={t} />
                ))}
              </ul>
            )}
          </Panel>
        )}
      </section>
    </main>
  );
}
