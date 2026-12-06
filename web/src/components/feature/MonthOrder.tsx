import { useId } from "react";

import type { MonthStep } from "@/services/types";
import { formatINR } from "@/utils/money";

const STATE: Record<MonthStep["status"], { dot: string; label: string }> = {
  done: { dot: "bg-good", label: "Done" },
  ok: { dot: "bg-good", label: "On track" },
  todo: { dot: "bg-muted-foreground/70", label: "To do" },
  late: { dot: "bg-warn", label: "Not seen yet" },
  over: { dot: "bg-over", label: "Over" },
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
      <ol className="glass m-0 list-none overflow-hidden rounded-2xl p-0">
        {steps.map((s, i) => (
          <li key={s.key} data-status={s.status} className="ledger-row block px-4 py-3.5 md:px-5">
            <div className="flex items-baseline gap-3 text-[17px] md:text-[15px]">
              <span aria-hidden className={`h-2 w-2 shrink-0 translate-y-[-2px] rounded-full ${STATE[s.status].dot}`} />
              <span className="flex-1">
                {numbered && `${i + 1}. `}
                {s.title}
                <span className="sr-only">: {STATE[s.status].label}</span>
              </span>
              <span className="tabular-nums">{formatINR(s.amount_paise)}</span>
            </div>
            <p className="m-0 mt-0.5 pl-5 text-[15px] text-muted-foreground md:text-[13px]">{s.detail}</p>
          </li>
        ))}
      </ol>
    </section>
  );
}
