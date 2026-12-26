import { ChevronLeft, ChevronRight, Plus, SlidersHorizontal } from "lucide-react";
import { Fragment, useState } from "react";
import { Link } from "react-router-dom";

import { Input } from "@/components/ui/input";
import { Panel, pillClass } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import { Select } from "@/components/ui/select";
import { PanelSkeleton } from "@/components/ui/skeleton";
import { SoonBills } from "@/money/bills/Soon";
import { AddTxn } from "@/money/transactions/AddTxn";
import { Breakdown } from "@/money/transactions/Breakdown";
import { FileMany } from "@/money/transactions/FileMany";
import { TxnSheet } from "@/money/transactions/TxnForm";
import { TxnRow } from "@/money/transactions/TxnRow";
import { useTxns } from "@/money/transactions/api";
import { todayIst } from "@/utils/day";
import { categoryLabel, isDates } from "@/money/transactions/categories";
import { monthAndYear, shiftMonth, shortDate } from "@/money/format";
import { cn } from "@/utils/cn";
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

/** How many payments show before "Show more". */
const PAGE = 40;

/** "Today", "Yesterday", or "Sat, 12 Dec": the heading over a day's payments. */
function dayHeading(day: string, today: string): string {
  const back = Math.round((Date.parse(today) - Date.parse(day)) / 86_400_000);
  if (back === 0) return "Today";
  if (back === 1) return "Yesterday";
  const weekday = new Date(`${day}T00:00:00Z`).toLocaleDateString("en-GB", { weekday: "short", timeZone: "UTC" });
  return `${weekday}, ${shortDate(day)}`;
}

/**
 * Money › Spending. Payments: a month's transactions under their days, newest first; the whole of a
 * row is what you tap to open it, and Add, Filter and search sit in one line above them. Summary:
 * this pay period's breakdown. This month starts with what leaves next (`SoonBills`); "Choose several"
 * turns the rows into ticks, to file them together.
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
  const [view, setView] = useState<"payments" | "summary">("payments");
  const [filtering, setFiltering] = useState(false);
  const [limit, setLimit] = useState(PAGE);
  const [adding, setAdding] = useState(false);
  /** The payment whose form is open, as it was tapped: it stays up if a refetch moves or drops its row. */
  const [open, setOpen] = useState<Txn | null>(null);
  const [added, setAdded] = useState(false);
  /** The rows ticked to file together; null while not choosing. */
  const [chosen, setChosen] = useState<ReadonlySet<string> | null>(null);
  const toggle = (id: string) =>
    setChosen((was) => {
      const next = new Set(was);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const waiting = rows.filter(FILTERS.Uncategorised.keep).length;
  const narrowed = [account, category].filter(Boolean).length;
  const page = shown.slice(0, limit);
  const go = (by: number) => {
    setMonth(shiftMonth(month, by));
    setLimit(PAGE);
    setChosen(null);
  };
  // Only what is on screen can be filed: a tick a filter has hidden does not count.
  const ticked = chosen ? shown.filter((t) => chosen.has(t.txn_id)).map((t) => t.txn_id) : [];
  const plain = filter === "All" && !query && !narrowed;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-4 px-4 py-6 md:px-8 md:py-8">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="m-0 text-page-title text-foreground">Spending</h1>
        <div className={segBarClass} role="group" aria-label="View">
          {(["payments", "summary"] as const).map((v) => (
            <button key={v} type="button" aria-pressed={view === v} className={segItemClass(view === v)} onClick={() => setView(v)}>
              {v === "payments" ? "Payments" : "Summary"}
            </button>
          ))}
        </div>
      </div>
      {view === "summary" ? (
        <Breakdown />
      ) : (
        <>
          <div className="flex items-center gap-2">
            <Input
              type="search"
              aria-label="Search payee or amount"
              placeholder="Payee or amount"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              className="min-w-0 flex-1 sm:max-w-sm"
            />
            <button type="button" className={cn(pillClass, "md:min-h-9")} aria-expanded={filtering} aria-controls="txn-filters" onClick={() => setFiltering(!filtering)}>
              <SlidersHorizontal aria-hidden className="h-4 w-4" />
              <span className="max-sm:sr-only">Filter</span>
              {narrowed > 0 && <span className="font-mono tabular-nums">{narrowed}</span>}
            </button>
            {!adding && (
              <button type="button" className={cn(pillClass, "md:min-h-9")} aria-label="Add a transaction" onClick={() => (setAdding(true), setAdded(false))}>
                <Plus aria-hidden className="h-4 w-4" />
                <span className="max-sm:sr-only">Add</span>
              </button>
            )}
          </div>
          {added && (
            <p role="status" className="surface-enter m-0 text-body-sm text-muted-foreground">
              Added.
            </p>
          )}
          {adding && (
            <Panel as="div" className="surface-enter">
              <AddTxn onClose={(done) => (setAdding(false), setAdded(done))} />
            </Panel>
          )}
          <div id="txn-filters" hidden={!filtering}>
            {filtering && (
              <div className="surface-enter grid grid-cols-2 gap-2 sm:flex">
                <Select aria-label="Account or card" value={account} onChange={(e) => setAccount(e.target.value)} className="h-11 w-full sm:w-auto md:h-9">
                  <option value="">Every account</option>
                  {accounts.map((a) => (
                    <option key={a} value={a}>
                      {a}
                    </option>
                  ))}
                </Select>
                <Select aria-label="Category" value={category} onChange={(e) => setCategory(e.target.value)} className="h-11 w-full sm:w-auto md:h-9">
                  <option value="">Every category</option>
                  {categories.map((c) => (
                    <option key={c} value={c}>
                      {categoryLabel(c)}
                    </option>
                  ))}
                </Select>
              </div>
            )}
          </div>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <button type="button" aria-label="Previous month" className={stepClass} onClick={() => go(-1)}>
                <ChevronLeft aria-hidden className="h-4 w-4" />
              </button>
              <p aria-live="polite" className="m-0 min-w-32 text-center text-label-md text-foreground">
                {monthAndYear(month)}
              </p>
              <button type="button" aria-label="Next month" className={stepClass} disabled={month >= thisMonth} onClick={() => go(1)}>
                <ChevronRight aria-hidden className="h-4 w-4" />
              </button>
            </div>
            <div className="flex items-center gap-3">
              {txns.data && <p className="m-0 text-label-sm text-muted-foreground">{shown.length} shown</p>}
              {shown.length > 1 && !chosen && (
                <button type="button" className={cn(pillClass, "md:min-h-9")} onClick={() => setChosen(new Set())}>
                  Choose several
                </button>
              )}
            </div>
          </div>
          <div className="flex items-center justify-between gap-3">
            <div className={segBarClass} role="group" aria-label="Show">
              {(Object.keys(FILTERS) as Filter[]).map((f) => (
                <button
                  key={f}
                  type="button"
                  aria-pressed={filter === f}
                  aria-label={f}
                  className={segItemClass(filter === f)}
                  onClick={() => (setFilter(f), setLimit(PAGE))}
                >
                  {f}
                  {f === "Uncategorised" && waiting > 0 && <span className="font-mono tabular-nums">{waiting}</span>}
                </button>
              ))}
            </div>
            <Link to="/money/transactions/payees" viewTransition className="inline-flex min-h-11 shrink-0 items-center text-label-sm text-foreground underline underline-offset-2">
              Sort by payee
            </Link>
          </div>
          {month === thisMonth && plain && !chosen && <SoonBills />}
          <section aria-labelledby="txns-h" className="flex flex-col gap-3">
            <h2 id="txns-h" className="sr-only">
              {FILTERS[filter].title}
            </h2>
            {txns.error && <Panel role="alert">{txns.error.message}</Panel>}
            {txns.isPending && <PanelSkeleton rows={7} label="Loading payments" />}
            {txns.data && (
              <Panel as="div" className="overflow-hidden py-0 md:py-0">
                {shown.length === 0 ? (
                  <p className="m-0 py-3 text-body-md text-muted-foreground">{query || account || category ? "Nothing matches." : FILTERS[filter].empty}</p>
                ) : (
                  <ul aria-label="Transactions" className="m-0 list-none p-0">
                    {page.map((t, i) => (
                      <Fragment key={t.txn_id}>
                        {page[i - 1]?.occurred_on.slice(0, 10) !== t.occurred_on.slice(0, 10) && (
                          <li role="presentation" className="-mx-4 bg-raised px-4 py-1.5 md:-mx-6 md:px-6">
                            <h3 className="m-0 text-label-sm text-muted-foreground">{dayHeading(t.occurred_on.slice(0, 10), today)}</h3>
                          </li>
                        )}
                        <TxnRow t={t} onOpen={setOpen} tick={chosen ? { on: chosen.has(t.txn_id), toggle: () => toggle(t.txn_id) } : undefined} />
                      </Fragment>
                    ))}
                  </ul>
                )}
              </Panel>
            )}
            {shown.length > limit && (
              <button type="button" className={cn(pillClass, "self-center px-6")} onClick={() => setLimit(limit + PAGE)}>
                Show {Math.min(PAGE, shown.length - limit)} more
              </button>
            )}
            {chosen && <FileMany ids={ticked} onDone={() => setChosen(null)} />}
          </section>
        </>
      )}
      {open && <TxnSheet key={open.txn_id} t={rows.find((r) => r.txn_id === open.txn_id) ?? open} onClose={() => setOpen(null)} />}
    </main>
  );
}
