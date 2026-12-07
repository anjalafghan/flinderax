import { useId } from "react";

import type { MonthStep } from "@/services/types";
import { formatINR } from "@/utils/money";

const STATE: Record<MonthStep["status"], { dot: string; text: string; label: string }> = {
  done: { dot: "bg-accent-emerald", text: "text-accent-emerald", label: "Done" },
  ok: { dot: "bg-accent-emerald", text: "text-accent-emerald", label: "On track" },
  todo: { dot: "bg-muted-foreground", text: "text-muted-foreground", label: "To do" },
  late: { dot: "bg-accent-amber", text: "text-accent-amber", label: "Not seen yet" },
  over: { dot: "bg-accent-red", text: "text-accent-red", label: "Over" },
};

/** The month in order, so the order is something to check off: save, invest, needs, wants, dates, spend. */
export function MonthOrder({
  steps,
  title = "Your month, in order",
  numbered = true,
}: {
  steps: MonthStep[];
  title?: string;
  numbered?: boolean;
}) {
  const id = useId();
  if (!steps.length) return null;
  return (
    <section aria-labelledby={id}>
      <h2 id={id} className="section-head">
        {title}
      </h2>
      <ol className="m-0 grid list-none gap-3 p-0 sm:grid-cols-2 md:gap-4 xl:grid-cols-3">
        {steps.map((s, i) => (
          <li
            key={s.key}
            data-status={s.status}
            className="flex flex-col gap-2 rounded-2xl border border-separator bg-card p-4 md:p-5"
          >
            <div className="flex items-center justify-between gap-3">
              <span className={`flex items-center gap-1.5 font-mono text-[11px] font-semibold uppercase tracking-[0.06em] ${STATE[s.status].text}`} aria-hidden>
                <span className={`h-1.5 w-1.5 rounded-full ${STATE[s.status].dot}`} />
                {STATE[s.status].label}
              </span>
              <span className="font-mono text-[14px] font-semibold tabular-nums">{formatINR(s.amount_paise)}</span>
            </div>
            <span className="font-display text-[16px] font-semibold leading-[22px]">
              {numbered && `${i + 1}. `}
              {s.title}
              <span className="sr-only">: {STATE[s.status].label}</span>
            </span>
            <p className="m-0 text-[13px] leading-[18px] text-muted-foreground">{s.detail}</p>
          </li>
        ))}
      </ol>
    </section>
  );
}
