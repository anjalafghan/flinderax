import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { PanelSkeleton } from "@/components/ui/skeleton";
import api from "@/services/api";
import type { HabitDay, HabitYear as Year } from "@/services/generated";
import { cn } from "@/utils/cn";
import { weekKeys } from "./goodWeek";

const DAY = 86_400_000;
const ymd = (t: number) => new Date(t).toISOString().slice(0, 10);

type Mark = "done" | "missed" | "none" | "ahead";
const FILL: Record<Mark, string> = { done: "fill-accent-emerald", missed: "fill-muted-foreground/40", none: "fill-raised", ahead: "fill-none stroke-separator" };

/** Six months of one habit: a column a week, Monday on top. */
function Half({ year, second, mark }: { year: number; second: boolean; mark: (day: string) => Mark }) {
  const from = Date.UTC(year, second ? 6 : 0, 1);
  const to = Date.UTC(year, second ? 12 : 6, 1);
  const lead = (new Date(from).getUTCDay() + 6) % 7;
  const cells = [];
  for (let t = from; t < to; t += DAY) {
    const at = (t - from) / DAY + lead;
    const m = mark(ymd(t));
    cells.push(<rect key={t} x={Math.floor(at / 7) * 12 + 0.5} y={(at % 7) * 12 + 0.5} width={9} height={9} rx={2} data-mark={m} className={FILL[m]} />);
  }
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-1">
      <p className="m-0 text-body-sm text-muted-foreground">{second ? "July to December" : "January to June"}</p>
      <svg aria-hidden viewBox="0 0 324 84" className="h-auto w-full max-w-[420px]">
        {cells}
      </svg>
    </div>
  );
}

const HABITS = [
  ["gym", "Gym"],
  ["healthy", "Ate healthy"],
  ["dates", "Dates"],
] as const;

/** A year at a glance: a square a day for the gym, eating healthy and the days you had a date. */
export function HabitYear() {
  const [year, setYear] = useState(() => new Date().getFullYear());
  const q = useQuery({
    queryKey: [...weekKeys.week, "year", year],
    queryFn: () => api.get<Year>(`/api/week/year/${year}`).then((r) => r.data),
    placeholderData: (old) => old,
  });
  const y = q.data;
  if (q.isPending) return <PanelSkeleton rows={3} label="Loading the year" />;
  if (!y) return null;
  const days = new Map<string, HabitDay>(y.days.map((d) => [d.day, d]));
  const step = cn(pillClass, "w-11 px-0 md:w-9");
  return (
    <Panel aria-label="The year" className="flex flex-col gap-5">
      <div className="flex items-center justify-between gap-3">
        <SectionHead as="h3" title="The year" />
        <div className="flex items-center gap-1">
          <button type="button" aria-label="Year before" className={step} disabled={year <= y.first_year} onClick={() => setYear(year - 1)}>
            <ChevronLeft aria-hidden className="h-4 w-4" />
          </button>
          <span aria-live="polite" className="min-w-12 text-center font-mono text-body-md tabular-nums">
            {year}
          </span>
          <button type="button" aria-label="Year after" className={step} disabled={year >= Number(y.today.slice(0, 4))} onClick={() => setYear(year + 1)}>
            <ChevronRight aria-hidden className="h-4 w-4" />
          </button>
        </div>
      </div>
      {HABITS.map(([key, label]) => {
        const mark = (day: string): Mark => {
          if (day > y.today) return "ahead";
          const v = days.get(day)?.[key];
          return v === true ? "done" : v === false && key !== "dates" ? "missed" : "none";
        };
        const n = y.days.filter((d) => d[key] === true).length;
        return (
          <section key={key} aria-label={label} className="flex flex-col gap-2">
            <p className="m-0 flex items-baseline justify-between text-label-md text-foreground">
              {label}
              <span className="font-mono text-body-sm tabular-nums text-muted-foreground">
                {n} {n === 1 ? "day" : "days"}
              </span>
            </p>
            <div className="flex flex-col gap-3 md:flex-row md:gap-6">
              <Half year={year} second={false} mark={mark} />
              <Half year={year} second mark={mark} />
            </div>
          </section>
        );
      })}
      <p className="m-0 flex flex-wrap items-center gap-x-4 gap-y-1 text-body-sm text-muted-foreground">
        {(
          [
            ["bg-accent-emerald", "Done"],
            ["bg-muted-foreground/40", "Missed"],
            ["bg-raised", "Not answered"],
          ] as const
        ).map(([c, word]) => (
          <span key={word} className="inline-flex items-center gap-1.5">
            <span aria-hidden className={cn("h-2.5 w-2.5 rounded-[2px]", c)} />
            {word}
          </span>
        ))}
      </p>
    </Panel>
  );
}
