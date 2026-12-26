// The month in order (the old MonthOrder): save, invest, needs, dates, cards, spend, as the engine
// builds `Plan.order`. Each step says its state in words, not colour.
import { useId } from "react";

import { ChevronDown } from "lucide-react";
import { Panel } from "@/components/ui/panel";
import type { Step } from "@/services/generated";
import { inr } from "../format";

const STATE: Record<string, string> = {
  done: "Done",
  ok: "On track",
  todo: "To do",
  late: "Not seen yet",
  over: "Over",
};

export function MonthOrder({ steps, title = "Your month, in order" }: { steps: Step[]; title?: string }) {
  const id = useId();
  if (steps.length === 0) return null;
  return (
    <Panel aria-labelledby={id} className="py-2 md:py-3">
      <details className="group">
      <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between gap-3 [&::-webkit-details-marker]:hidden">
        <h2 id={id} className="m-0 text-section-title text-foreground">{title}</h2>
        <span className="flex items-center gap-2 text-label-sm text-muted-foreground">
          {`${steps.length} ${steps.length === 1 ? "step" : "steps"}`}
          <ChevronDown aria-hidden size={16} className="group-open:rotate-180" />
        </span>
      </summary>
      <ol className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {steps.map((s, i) => (
          <li key={s.key} data-status={s.status} className="flex flex-col gap-1 py-3">
            <div className="flex items-baseline justify-between gap-3">
              <span className="min-w-0 text-body-md font-semibold text-foreground">{`${i + 1}. ${s.title}`}</span>
              <span className="shrink-0 font-mono text-metric-md tabular-nums text-foreground">{inr(s.amount_paise)}</span>
            </div>
            <div className="flex items-baseline justify-between gap-3">
              <span className="min-w-0 break-words text-body-sm text-muted-foreground">{s.detail}</span>
              <span className="shrink-0 text-label-sm uppercase tracking-wider text-foreground">{STATE[s.status] ?? s.status}</span>
            </div>
          </li>
        ))}
      </ol>
      </details>
    </Panel>
  );
}
