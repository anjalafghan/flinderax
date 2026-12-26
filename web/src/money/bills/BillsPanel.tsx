import { useState } from "react";

import { Bar, Chip, Kpi, Panel, SectionHead } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import type { BillKind, BillLine, FundLine } from "@/services/generated";
import { inr, shortDate } from "../format";
import { useBillsOverview, usePutOffBill } from "./api";
import { BillsMonth } from "./BillsMonth";
import { Spotted } from "./Spotted";

const KIND: Record<BillKind, string> = {
  monthly: "Monthly",
  yearly: "Yearly",
  periodic: "Every few months",
  card_bill: "Card bill",
  date: "Date",
};

function BillRow({ line }: { line: BillLine }) {
  const putOff = usePutOffBill();
  const { bill } = line;
  return (
    <li className="flex items-center justify-between gap-3 px-4 py-3 md:px-6">
      <div className="flex min-w-0 items-center gap-3">
        <Chip>{shortDate(bill.date)}</Chip>
        <div className="flex min-w-0 flex-col gap-0.5">
          <span className="truncate text-body-md text-foreground" title={bill.label}>
            {bill.label}
          </span>
          <span className="flex flex-wrap items-center gap-x-2 text-body-sm text-muted-foreground">
            <span>{KIND[bill.kind]}</span>
            {line.covered_line && (
              <>
                <span aria-hidden>·</span>
                <span>{line.covered_line}</span>
              </>
            )}
            {line.put_off && bill.commitment_id && (
              <button
                type="button"
                className="inline-flex min-h-11 items-center text-body-sm text-muted-foreground underline-offset-4 transition-colors duration-180 ease-state hover:text-foreground hover:underline disabled:opacity-60"
                aria-label={`${line.put_off}: put ${bill.label} off a month`}
                disabled={putOff.isPending}
                onClick={() => putOff.submit({ id: bill.commitment_id! })}
              >
                {line.put_off}
              </button>
            )}
          </span>
          {putOff.error && <span className="text-body-sm text-accent-red">{putOff.error.message}</span>}
        </div>
      </div>
      <span className="shrink-0 font-mono text-body-md tabular-nums text-foreground">{inr(bill.amount_paise)}</span>
    </li>
  );
}

function FundRow({ f }: { f: FundLine }) {
  return (
    <li className="flex flex-col gap-2 py-3">
      <div className="flex items-baseline justify-between gap-2">
        <span className="min-w-0 truncate text-body-md text-foreground" title={f.fund.label}>
          {f.fund.label}
        </span>
        <span className="shrink-0 font-mono text-body-md tabular-nums text-foreground">{inr(f.fund.amount_paise)}</span>
      </div>
      <div role="progressbar" aria-label={`${f.fund.label} saved`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={f.pct}>
        <Bar pct={f.pct} />
      </div>
      <div className="flex justify-between gap-2 text-body-sm text-muted-foreground">
        <span>{inr(f.fund.saved_paise)} set aside</span>
        <span className="font-mono">
          Due {shortDate(f.fund.due)} · {f.pct}%
        </span>
      </div>
    </li>
  );
}

/**
 * Budget › Bills: the next 30 days by week, what is being saved up for, and repeating payments the
 * server spotted. Every figure and every word about money comes from `/api/bills/overview`.
 */
export function BillsPanel() {
  const { data, error } = useBillsOverview();
  const [view, setView] = useState<"list" | "month">("list");
  return (
    <section id="bills" aria-labelledby="bills-h" className="flex scroll-mt-32 flex-col gap-3">
      <SectionHead id="bills-h" title="Bills and fixed payments" note="next 30 days" />
      {error && <Panel role="alert">{error.message}</Panel>}
      {data && (
        <>
          <section aria-label="Bills summary" className="grid grid-cols-2 items-stretch gap-3 md:grid-cols-3">
            <Kpi label="Due in 30 days" value={inr(data.due_paise)} note={data.due_note} />
            <Kpi label="Due this week" value={inr(data.week_paise)} note={data.week_note} />
            <Kpi className="max-md:col-span-2" label="Saving up for" value={inr(data.saving_paise)} note={data.saving_note} />
          </section>
          <div className="grid grid-cols-1 items-start gap-3 lg:grid-cols-12">
            <div className="flex flex-col gap-3 lg:col-span-7">
              <div className={segBarClass} role="group" aria-label="Bills view">
                {(["list", "month"] as const).map((v) => (
                  <button key={v} type="button" aria-pressed={view === v} className={segItemClass(view === v)} onClick={() => setView(v)}>
                    {v === "list" ? "List" : "Month"}
                  </button>
                ))}
              </div>
              {view === "month" ? (
                <BillsMonth />
              ) : data.weeks.length === 0 ? (
                <Panel as="div">
                  <p className="m-0 text-body-sm text-muted-foreground">Nothing due in the next 30 days.</p>
                </Panel>
              ) : (
                data.weeks.map((w) => (
                  <Panel key={w.start} aria-label={w.label} className="flex flex-col gap-2 p-0 md:p-0">
                    <div className="flex items-baseline justify-between gap-3 px-4 pt-3 md:px-6 md:pt-4">
                      <h3 className="m-0 text-label-sm uppercase tracking-wider text-muted-foreground">{w.label}</h3>
                      <span className="font-mono text-body-sm tabular-nums text-muted-foreground">{inr(w.left_paise)}</span>
                    </div>
                    <ul className="m-0 list-none divide-y divide-separator p-0">
                      {w.bills.map((b, i) => (
                        <BillRow key={`${b.bill.date}-${b.bill.label}-${i}`} line={b} />
                      ))}
                    </ul>
                  </Panel>
                ))
              )}
              <Spotted />
            </div>
            {data.funds.length > 0 && (
              <Panel aria-labelledby="saving-up-h" className="flex flex-col gap-1 lg:col-span-5">
                <SectionHead id="saving-up-h" as="h3" title="Saving up for" note={`${data.saving_pct}%`} />
                <ul className="m-0 list-none divide-y divide-separator p-0">
                  {data.funds.map((f) => (
                    <FundRow key={`${f.fund.label}-${f.fund.due}`} f={f} />
                  ))}
                </ul>
              </Panel>
            )}
          </div>
        </>
      )}
    </section>
  );
}
