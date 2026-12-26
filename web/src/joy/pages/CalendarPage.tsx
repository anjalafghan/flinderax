import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, Heart } from "lucide-react";
import { useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { MonthGrid, type DayMark } from "@/components/ui/month-grid";
import { Panel, PillLink, SectionHead, pillClass } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import type { CalendarDate, CalendarOut } from "@/services/generated";
import { dayRange, dayWords, monthAndYear, shiftMonth } from "@/money/format";
import { todayIst } from "@/utils/day";
import { cn } from "@/utils/cn";
import { get } from "../api";
import { ErrorState } from "../components/ErrorState";
import { JarLoading } from "../components/JarLoading";
import { errText } from "../components/useBusy";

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
  const on = new Map<string, DayMark>();
  for (const d of v.dates) on.set(d.day, { mark: <Mark state={d.state} />, label: v.dates.filter((x) => x.day === d.day).map((x) => x.title).join(", ") });
  return <MonthGrid month={v.month} today={v.today} label={monthAndYear(v.month)} on={on} picked={picked} onPick={onPick} />;
}

const DAY = 86_400_000;
const addDays = (day: string, n: number) => new Date(Date.parse(day) + n * DAY).toISOString().slice(0, 10);
/** The Monday of `day`'s week. */
const monday = (day: string) => addDays(day, -((new Date(`${day}T00:00:00Z`).getUTCDay() + 6) % 7));
const monthQuery = (month: string) => ({ queryKey: ["joy", "calendar", month], queryFn: () => get<CalendarOut>(`/api/dates/calendar/${month}`) });

/** Seven days from Monday, each with its dates; a week can reach into two months. */
function Week({ from, today }: { from: string; today: string }) {
  const a = useQuery(monthQuery(from.slice(0, 7)));
  const b = useQuery(monthQuery(addDays(from, 6).slice(0, 7)));
  const failed = a.error ?? b.error;
  if (failed) return <p role="alert" className="m-0 text-body-md text-accent-red">{errText(failed)}</p>;
  if (!a.data || !b.data) return <p role="status" className="m-0 text-body-md text-muted-foreground">Opening the week…</p>;
  const dates = a.data.month === b.data.month ? a.data.dates : [...a.data.dates, ...b.data.dates];
  return (
    <ol aria-label="The week" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
      {Array.from({ length: 7 }, (_, i) => addDays(from, i)).map((day) => {
        const on = dates.filter((d) => d.day === day);
        return (
          <li key={day} aria-current={day === today ? "date" : undefined} className="flex min-h-14 flex-col justify-center py-1.5">
            <span className={cn("text-body-sm", day === today ? "font-semibold text-foreground" : "text-muted-foreground")}>
              {dayWords(day)}
              {day === today && " · Today"}
            </span>
            {on.length > 0 && <Dates rows={on} label={dayWords(day)} />}
          </li>
        );
      })}
    </ol>
  );
}

/**
 * Us › Calendar: a month of dates as a grid or a list, or one week, had and still to come, with what is coming up
 * under it. The year in review is "Year so far".
 */
export default function CalendarPage() {
  const [params, setParams] = useSearchParams();
  const today = todayIst();
  const now = today.slice(0, 7);
  const month = /^\d{4}-\d{2}$/.test(params.get("month") ?? "") ? params.get("month")! : now;
  const [view, setView] = useState<"month" | "week" | "list">("month");
  const [picked, setPicked] = useState<string | null>(null);
  const [week, setWeek] = useState(() => monday(today));
  const q = useQuery({ ...monthQuery(month), placeholderData: (old) => old });
  const go = (to: string) => {
    setPicked(null);
    setParams(to === now ? {} : { month: to }, { replace: true });
  };
  if (q.isPending) return <JarLoading>Opening our calendar…</JarLoading>;
  if (q.isError) return <ErrorState message={errText(q.error)} onRetry={() => void q.refetch()} />;
  const v = q.data;
  const weekly = view === "week";
  const step = (by: number) => (weekly ? setWeek(addDays(week, 7 * by)) : go(shiftMonth(month, by)));
  const show = (k: typeof view) => {
    // The week opens in the month on show, on today's when that is this month.
    if (k === "week") setWeek(monday(month === now ? today : `${month}-01`));
    setView(k);
  };
  const shown = picked ? v.dates.filter((d) => d.day === picked) : [];
  const arrow = cn(pillClass, "w-11 px-0");
  return (
    <div className="mx-auto flex w-full max-w-[720px] flex-col gap-4 py-2">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="m-0 text-page-title text-foreground">Calendar</h1>
        <PillLink to="/joy/year">Year so far</PillLink>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className={segBarClass} role="group" aria-label="View">
          {(["month", "week", "list"] as const).map((k) => (
            <button key={k} type="button" aria-pressed={view === k} className={segItemClass(view === k)} onClick={() => show(k)}>
              {k === "month" ? "Month" : k === "week" ? "Week" : "List"}
            </button>
          ))}
        </div>
        <div className="flex items-center gap-1">
          <button type="button" aria-label={weekly ? "Week before" : "Month before"} className={arrow} onClick={() => step(-1)}>
            <ChevronLeft aria-hidden className="h-4 w-4" />
          </button>
          <button type="button" className={pillClass} disabled={weekly ? week === monday(today) : month === now} onClick={() => (weekly ? setWeek(monday(today)) : go(now))}>
            Today
          </button>
          <button type="button" aria-label={weekly ? "Week after" : "Month after"} className={arrow} onClick={() => step(1)}>
            <ChevronRight aria-hidden className="h-4 w-4" />
          </button>
        </div>
      </div>
      <Panel as="div" className="flex flex-col gap-4 max-md:[&_.text-body-sm]:text-[13px]">
        <SectionHead title={weekly ? dayRange(week, addDays(week, 6)) : monthAndYear(month)} note={weekly ? undefined : v.dates.length === 1 ? "1 date" : `${v.dates.length} dates`} />
        {weekly ? (
          <Week from={week} today={today} />
        ) : view === "month" ? (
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
