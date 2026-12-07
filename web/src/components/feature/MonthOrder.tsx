import { useId } from "react";

import { Bar, SectionHead, type Accent } from "@/components/ui/panel";
import type { MonthStep } from "@/services/types";
import { formatINR } from "@/utils/money";
import { cn } from "@/utils/cn";

/** Each state keeps one colour, for the label and the bar: to do red, done emerald, on track blue. */
const STATE: Record<MonthStep["status"], { text: string; bar: Accent; label: string }> = {
  done: { text: "text-accent-emerald", bar: "emerald", label: "Done" },
  ok: { text: "text-accent-blue", bar: "blue", label: "On track" },
  todo: { text: "text-accent-red", bar: "red", label: "To do" },
  late: { text: "text-muted-foreground", bar: "shade", label: "Not seen yet" },
  over: { text: "text-accent-red", bar: "red", label: "Over" },
};

/**
 * The month in order, so the order is something to check off: save, invest, needs, wants, dates, spend.
 * Each step is a card: "1. INVEST · TO DO" and its amount, what it is, and a bar. `progress` (0-100 per
 * step) fills the bar where there is a true share to show; a step that is done is full.
 */
export function MonthOrder({
  steps,
  title = "Your month, in order",
  numbered = true,
  note,
  progress = {},
}: {
  steps: MonthStep[];
  title?: string;
  numbered?: boolean;
  note?: string;
  progress?: Partial<Record<MonthStep["key"], number>>;
}) {
  const id = useId();
  if (!steps.length) return null;
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3 md:gap-4">
      <SectionHead
        id={id}
        title={title}
        note={note ?? `${steps.length} ${steps.length === 1 ? "step" : "steps"}`}
      />
      <ol className="m-0 grid list-none items-stretch gap-3 p-0 sm:grid-cols-2 md:gap-4 lg:grid-cols-3">
        {steps.map((s, i) => {
          const st = STATE[s.status];
          const pct = s.status === "done" ? 100 : (progress[s.key] ?? 0);
          return (
            <li
              key={s.key}
              data-status={s.status}
              className="flex h-full flex-col justify-between gap-2 rounded-card border border-separator bg-card p-4 md:gap-3 md:p-5"
            >
              <div className="flex items-center justify-between gap-3">
                <span className={cn("font-mono text-label-sm uppercase", st.text)}>
                  {numbered && `${i + 1}. `}
                  {s.title} · {st.label}
                </span>
                <span className="font-mono text-metric-md tabular-nums text-foreground">{formatINR(s.amount_paise)}</span>
              </div>
              <p className="m-0 text-body-sm text-muted-foreground">{s.detail}</p>
              <Bar pct={pct} accent={st.bar} />
            </li>
          );
        })}
      </ol>
    </section>
  );
}
