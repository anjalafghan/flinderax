import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, Heart } from "lucide-react";
import { useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { Panel, PillLink, SectionHead, pillClass } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import type { CalendarDate, CalendarOut } from "@/services/generated";
import { monthAndYear, shortDate } from "@/money/format";
import { cn } from "@/utils/cn";
import { get } from "../api";
import { ErrorState } from "../components/ErrorState";
import { JarLoading } from "../components/JarLoading";
import { errText } from "../components/useBusy";

const WEEK = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAY = 86_400_000;

function shift(month: string, by: number): string {
  const [y, m] = month.split("-").map(Number);
  return new Date(Date.UTC(y!, m! - 1 + by, 1)).toISOString().slice(0, 7);
}

/** "Sat, 12 Dec". */
const dayWords = (day: string) => `${WEEK[(new Date(`${day}T00:00:00Z`).getUTCDay() + 6) % 7]}, ${shortDate(day)}`;

/** The mark of a day's date: a filled heart for one you had, an outline for one to come. */
function Mark({ state }: { state: CalendarDate["state"] }) {
  return <Heart aria-hidden className={cn("h-3.5 w-3.5 text-blush", state !== "planned" && "fill-current")} strokeWidth={2.2} />;
}

function Dates({ rows, label }: { rows: CalendarDate[]; label: string }) {
  return (
    <ul aria-label={label} className="m-0 flex list-none flex-col divide-y divide-separator p-0">
      {rows.map((d) => (
        <li key={`${d.href}-${d.day}`}>
          <Link to={d.href} className="flex min-h-11 items-center gap-3 py-2 text-foreground no-underline hover:underline">
            <Mark state={d.state} />
            <span className="flex min-w-0 flex-1 flex-col">
              <span className="text-label-md">{d.title}</span>
              <span className="text-body-sm text-muted-foreground">
                {dayWords(d.day)}
                {d.rating > 0 && <span aria-label={`, ${d.rating} of 5`}> · {"♥".repeat(d.rating)}</span>}
              </span>
            </span>
            {d.cost && (
              <span className="shrink-0 font-mono text-body-md tabular-nums text-muted-foreground">
                {d.state === "planned" ? `about ${d.cost}` : d.cost}
              </span>
            )}
          </Link>
        </li>
      ))}
    </ul>
  );
}

function Grid({ v, picked, onPick }: { v: CalendarOut; picked: string | null; onPick: (day: string) => void }) {
  const first = Date.parse(`${v.month}-01T00:00:00Z`);
  const lead = (new Date(first).getUTCDay() + 6) % 7;
  const n = new Date(Date.UTC(Number(v.month.slice(0, 4)), Number(v.month.slice(5)), 0)).getUTCDate();
  const on = new Map<string, CalendarDate[]>();
  for (const d of v.dates) on.set(d.day, [...(on.get(d.day) ?? []), d]);
  return (
    <div className="grid grid-cols-7 gap-1" role="group" aria-label={monthAndYear(v.month)}>
      {WEEK.map((w) => (
        <span key={w} aria-hidden className="pb-1 text-center text-body-sm text-muted-foreground">
          {w.slice(0, 1)}
        </span>
      ))}
      {Array.from({ length: lead }, (_, i) => (
        <span key={`x${i}`} aria-hidden />
      ))}
      {Array.from({ length: n }, (_, i) => {
        const day = new Date(first + i * DAY).toISOString().slice(0, 10);
        const dates = on.get(day);
        const cell = cn(
          "flex min-h-12 flex-col items-center justify-center gap-0.5 rounded-input border text-body-sm tabular-nums",
          day === v.today ? "border-foreground font-semibold text-foreground" : "border-separator text-muted-foreground",
        );
        return dates ? (
          <button
            key={day}
            type="button"
            aria-pressed={picked === day}
            aria-label={`${dayWords(day)}: ${dates.map((d) => d.title).join(", ")}`}
            className={cn(cell, "bg-card transition-colors duration-180 ease-state hover:bg-raised", picked === day && "bg-raised")}
            onClick={() => onPick(day)}
          >
            {i + 1}
            <Mark state={dates[0]!.state} />
          </button>
        ) : (
          <span key={day} className={cell} aria-current={day === v.today ? "date" : undefined}>
            {i + 1}
            <span aria-hidden className="h-3.5" />
          </span>
        );
      })}
    </div>
  );
}

/**
 * Us › Calendar: a month of dates as a grid or a list, had and still to come, with what is coming up
 * under it. The year in review is "Year so far".
 */
export default function CalendarPage() {
  const [params, setParams] = useSearchParams();
  const now = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Kolkata" }).slice(0, 7);
  const month = /^\d{4}-\d{2}$/.test(params.get("month") ?? "") ? params.get("month")! : now;
  const [view, setView] = useState<"month" | "list">("month");
  const [picked, setPicked] = useState<string | null>(null);
  const q = useQuery({ queryKey: ["joy", "calendar", month], queryFn: () => get<CalendarOut>(`/api/dates/calendar/${month}`), placeholderData: (old) => old });
  const go = (to: string) => {
    setPicked(null);
    setParams(to === now ? {} : { month: to }, { replace: true });
  };
  if (q.isPending) return <JarLoading>Opening our calendar…</JarLoading>;
  if (q.isError) return <ErrorState message={errText(q.error)} onRetry={() => void q.refetch()} />;
  const v = q.data;
  const shown = picked ? v.dates.filter((d) => d.day === picked) : [];
  const step = cn(pillClass, "w-11 px-0");
  return (
    <div className="mx-auto flex w-full max-w-[720px] flex-col gap-4 py-2">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="m-0 text-page-title text-foreground">Calendar</h1>
        <PillLink to="/joy/year">Year so far</PillLink>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className={segBarClass} role="group" aria-label="View">
          {(["month", "list"] as const).map((k) => (
            <button key={k} type="button" aria-pressed={view === k} className={segItemClass(view === k)} onClick={() => setView(k)}>
              {k === "month" ? "Month" : "List"}
            </button>
          ))}
        </div>
        <div className="flex items-center gap-1">
          <button type="button" aria-label="Month before" className={step} onClick={() => go(shift(month, -1))}>
            <ChevronLeft aria-hidden className="h-4 w-4" />
          </button>
          <button type="button" className={pillClass} disabled={month === now} onClick={() => go(now)}>
            Today
          </button>
          <button type="button" aria-label="Month after" className={step} onClick={() => go(shift(month, 1))}>
            <ChevronRight aria-hidden className="h-4 w-4" />
          </button>
        </div>
      </div>
      <Panel as="div" className="flex flex-col gap-4">
        <SectionHead title={monthAndYear(month)} note={v.dates.length === 1 ? "1 date" : `${v.dates.length} dates`} />
        {view === "month" ? (
          <>
            <Grid v={v} picked={picked} onPick={(d) => setPicked(picked === d ? null : d)} />
            {shown.length > 0 && (
              <div className="surface-enter">
                <Dates rows={shown} label={dayWords(picked!)} />
              </div>
            )}
          </>
        ) : v.dates.length > 0 ? (
          <Dates rows={v.dates} label="This month's dates" />
        ) : (
          <p className="m-0 text-body-md text-muted-foreground">Nothing in this month.</p>
        )}
      </Panel>
      <Panel aria-labelledby="coming-h" className="flex flex-col gap-3">
        <SectionHead id="coming-h" title="Coming up" />
        {v.coming.length > 0 ? (
          <Dates rows={v.coming} label="Coming up" />
        ) : (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="m-0 text-body-md text-muted-foreground">No date planned yet.</p>
            <PillLink to="/joy">Draw a slip</PillLink>
          </div>
        )}
      </Panel>
    </div>
  );
}
