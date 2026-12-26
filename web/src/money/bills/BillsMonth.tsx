import { ChevronLeft, ChevronRight } from "lucide-react";
import { useState } from "react";

import { MonthGrid, type DayMark } from "@/components/ui/month-grid";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import type { Bill } from "@/services/generated";
import { cn } from "@/utils/cn";
import { todayIst } from "@/utils/day";
import { dayWords, inr, monthAndYear, shiftMonth } from "../format";
import { useMonthBills } from "./api";

/** A month of bills, each on its day; a day's bills open under the grid. */
export function BillsMonth() {
  const today = todayIst();
  const [month, setMonth] = useState(today.slice(0, 7));
  const [picked, setPicked] = useState<string | null>(null);
  const q = useMonthBills(month);
  const bills = q.data ?? [];
  const by = new Map<string, Bill[]>();
  for (const b of bills) by.set(b.date, [...(by.get(b.date) ?? []), b]);
  const on = new Map<string, DayMark>(
    [...by].map(([day, list]) => [
      day,
      { label: list.map((b) => `${b.label} ${inr(b.amount_paise)}`).join(", "), mark: <span aria-hidden className="flex h-3.5 items-center gap-0.5">{list.slice(0, 3).map((_, i) => <span key={i} className="h-1.5 w-1.5 rounded-pill bg-accent-blue" />)}</span> },
    ]),
  );
  const go = (by: number) => {
    setMonth(shiftMonth(month, by));
    setPicked(null);
  };
  const shown = picked ? (by.get(picked) ?? []) : [];
  const step = cn(pillClass, "w-11 px-0");
  return (
    <Panel as="div" className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-3">
        <SectionHead as="h3" title={monthAndYear(month)} />
        <div className="flex gap-1">
          <button type="button" aria-label="Month before" className={step} onClick={() => go(-1)}>
            <ChevronLeft aria-hidden className="h-4 w-4" />
          </button>
          <button type="button" aria-label="Month after" className={step} onClick={() => go(1)}>
            <ChevronRight aria-hidden className="h-4 w-4" />
          </button>
        </div>
      </div>
      {q.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{q.error.message}</p>}
      <MonthGrid month={month} today={today} label={`Bills in ${monthAndYear(month)}`} on={on} picked={picked} onPick={(d) => setPicked(picked === d ? null : d)} />
      {picked ? (
        <ul aria-label={dayWords(picked)} className="surface-enter m-0 list-none divide-y divide-separator p-0">
          {shown.map((b, i) => (
            <li key={`${b.label}-${i}`} className="flex min-h-11 items-center justify-between gap-3 py-2 text-body-md">
              <span className="min-w-0 wrap-anywhere">{b.label}</span>
              <span className="shrink-0 font-mono tabular-nums">{inr(b.amount_paise)}</span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="m-0 text-body-sm text-muted-foreground">{q.data && bills.length === 0 ? "Nothing due this month." : "Tap a day with a dot to see what is due."}</p>
      )}
    </Panel>
  );
}
