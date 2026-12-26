import { useState } from "react";

import { Bar, Kpi, Panel } from "@/components/ui/panel";
import type { GroupSpend } from "@/services/generated";
import { cn } from "@/utils/cn";
import { against, dayRange, inr, shortDate } from "../format";
import { payeeName } from "../payee";
import { useSpending } from "./api";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const monthShort = (ym: string) => MONTHS[Number(ym.slice(5, 7)) - 1] ?? ym;

const listHead = "m-0 text-label-sm uppercase tracking-wide text-muted-foreground";

/** One group's line (Food, Travel, ...): a tap opens the tags inside it. Labels come from the server. */
function GroupLine({ g }: { g: GroupSpend }) {
  const [open, setOpen] = useState(false);
  const single = g.categories.length === 1 && g.categories[0]!.category === g.key;
  return (
    <li className="flex flex-col gap-1">
      <button
        type="button"
        aria-label={`${g.label} ${inr(g.paise)}`}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex min-h-11 flex-col justify-center gap-1 rounded-card text-left transition-colors duration-180 ease-state hover:bg-raised"
      >
        <span className="flex w-full items-baseline justify-between gap-3 text-body-md">
          <span className="truncate text-foreground">
            {g.label}
            {!single && <span className="text-muted-foreground"> · {g.categories.length}</span>}
          </span>
          <span className="shrink-0 font-mono tabular-nums text-foreground">{inr(g.paise)}</span>
        </span>
        <Bar pct={g.share_bps / 100} />
        {g.before_paise != null && <span className="text-body-sm text-muted-foreground">{against(g.paise, g.before_paise)} last period</span>}
      </button>
      {open && (
        <ul aria-label={`${g.label} tags`} className={cn("surface-enter m-0 flex list-none flex-col gap-1 border-l border-separator py-1 pl-3")}>
          {g.categories.map((c) => (
            <li key={c.category} aria-label={`${c.label} ${inr(c.paise)}`} className="flex items-baseline justify-between gap-3 text-body-sm">
              <span className="truncate text-muted-foreground">{c.label}</span>
              <span className="shrink-0 font-mono tabular-nums text-foreground">{inr(c.paise)}</span>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

/**
 * Money › Spending's breakdown: this pay period's money in and out, where the spending went by
 * category and payee, and the last six months. Every figure and every bar's length comes from the
 * server (`rules::spending_breakdown`); this only draws them.
 */
export function Breakdown() {
  const spending = useSpending();
  const b = spending.data;
  if (spending.error) return <Panel role="alert">{spending.error.message}</Panel>;
  // Nothing drawn until the breakdown has come (or if what came is not one).
  if (!b?.categories) return null;
  return (
    <Panel as="section" aria-labelledby="breakdown-h" className="surface-enter flex flex-col gap-5">
      <header className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 id="breakdown-h" className="m-0 text-section-title text-foreground">
          This pay period
        </h2>
        <p className="m-0 text-body-sm text-muted-foreground">{dayRange(b.start, b.end)}</p>
      </header>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <Kpi label="Money in" dot="emerald" value={inr(b.in_paise)} />
        <Kpi label="Spent" dot="red" value={inr(b.out_paise)} note={b.refunds_paise > 0 ? `${inr(b.refunds_paise)} refunded` : undefined} />
        <Kpi label="Left over" value={inr(b.net_paise)} />
      </div>
      {b.before && (
        <p className="m-0 text-body-md text-foreground">
          You've spent {against(b.out_paise, b.before.paise)} at this point last period ({inr(b.before.paise)} by {shortDate(b.before.by)}).
          {b.before.average_paise != null && ` The last three periods averaged ${inr(b.before.average_paise)} by this point.`}
          {b.before.cards_from && ` Joy has read your cards only since ${shortDate(b.before.cards_from)}, so card spending before that isn't counted.`}
        </p>
      )}
      {b.categories.length === 0 ? (
        <p className="m-0 text-body-md text-muted-foreground">Nothing spent yet this pay period.</p>
      ) : (
        <div className="grid gap-5 md:grid-cols-2">
          <div className="flex flex-col gap-2">
            <h3 id="by-category-h" className={listHead}>
              By category
            </h3>
            <ul aria-labelledby="by-category-h" className="m-0 flex list-none flex-col gap-1.5 p-0">
              {(b.groups ?? []).map((g) => (
                <GroupLine key={g.key} g={g} />
              ))}
            </ul>
          </div>
          <div className="flex flex-col gap-2">
            <h3 id="top-payees-h" className={listHead}>
              Top payees
            </h3>
            <ul aria-labelledby="top-payees-h" className="m-0 flex list-none flex-col p-0">
              {b.payees.map((p) => (
                <li key={p.payee} aria-label={`${p.payee} ${inr(p.paise)}`} className="flex items-baseline justify-between gap-3 border-b border-separator py-2 text-body-md last:border-b-0">
                  <span className="min-w-0 truncate text-foreground">
                    {payeeName(p.payee)}
                    <span className="text-muted-foreground"> · {p.count}×</span>
                  </span>
                  <span className="shrink-0 font-mono tabular-nums text-foreground">{inr(p.paise)}</span>
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}
      <div className="flex flex-col gap-2">
        <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
          <h3 id="months-h" className={listHead}>
            Last 6 months
          </h3>
          {/* The bars read the transactions, not the plan: money out, not Spent. */}
          <ul aria-label="What the bars show" className="m-0 flex list-none gap-3 p-0 text-label-sm text-muted-foreground">
            <li className="flex items-center gap-1.5">
              <span aria-hidden className="size-2 rounded-full bg-accent-emerald" />
              Money in
            </li>
            <li className="flex items-center gap-1.5">
              <span aria-hidden className="size-2 rounded-full bg-accent-red" />
              Money out
            </li>
          </ul>
        </div>
        <ul aria-labelledby="months-h" className="m-0 grid list-none grid-cols-6 gap-2 p-0">
          {b.months.map((m) => (
            <li key={m.month} aria-label={`${monthShort(m.month)}: money in ${inr(m.in_paise)}, money out ${inr(m.out_paise)}`} className="flex flex-col gap-1">
              <div className="flex h-24 items-end justify-center gap-1" aria-hidden>
                <span className="w-2.5 rounded-t-sm bg-accent-emerald" style={{ height: `${m.in_bps / 100}%` }} />
                <span className="w-2.5 rounded-t-sm bg-accent-red" style={{ height: `${m.out_bps / 100}%` }} />
              </div>
              <span className="text-center text-label-sm text-muted-foreground">{monthShort(m.month)}</span>
            </li>
          ))}
        </ul>
      </div>
    </Panel>
  );
}
