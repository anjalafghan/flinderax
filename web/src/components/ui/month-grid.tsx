import type { ReactNode } from "react";

import { WEEK, dayWords } from "@/money/format";
import { cn } from "@/utils/cn";

const DAY = 86_400_000;

/** What a day of the grid holds: its mark, and the words for a screen reader. */
export type DayMark = { mark: ReactNode; label: string };

/** A month, Monday first: a day with something on it is a button, the rest are plain numbers. */
export function MonthGrid({ month, today, label, on, picked, onPick }: { month: string; today: string; label: string; on: Map<string, DayMark>; picked: string | null; onPick: (day: string) => void }) {
  const first = Date.parse(`${month}-01T00:00:00Z`);
  const lead = (new Date(first).getUTCDay() + 6) % 7;
  const n = new Date(Date.UTC(Number(month.slice(0, 4)), Number(month.slice(5)), 0)).getUTCDate();
  return (
    <div className="grid grid-cols-7 gap-1" role="group" aria-label={label}>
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
        const has = on.get(day);
        const cell = cn(
          "flex min-h-12 flex-col items-center justify-center gap-0.5 rounded-input border text-body-sm tabular-nums",
          day === today ? "border-foreground font-semibold text-foreground" : "border-separator text-muted-foreground",
        );
        return has ? (
          <button
            key={day}
            type="button"
            aria-pressed={picked === day}
            aria-label={`${dayWords(day)}: ${has.label}`}
            className={cn(cell, "bg-card transition-colors duration-180 ease-state hover:bg-raised", picked === day && "bg-raised")}
            onClick={() => onPick(day)}
          >
            {i + 1}
            {has.mark}
          </button>
        ) : (
          <span key={day} className={cell} aria-current={day === today ? "date" : undefined}>
            {i + 1}
            <span aria-hidden className="h-3.5" />
          </span>
        );
      })}
    </div>
  );
}
