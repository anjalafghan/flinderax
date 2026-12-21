import { useState } from "react";

import { ChevronDown, ChevronRight } from "lucide-react";
import { Eyebrow, Panel } from "@/components/ui/panel";
import type { HeldPart, Plan } from "@/services/generated";
import { HeldSheet } from "./HeldSheet";
import { inr, shortDate } from "./format";
import { heldWords } from "./words";

/**
 * Free to spend, then the money in hand said as what it is held for (O-1), each held part a button
 * that opens what is behind it (the fixed payments one by one, O-2); a week's worth and payday.
 */
export function Headline({ plan }: { plan: Plan }) {
  const days = plan.period.days_left;
  const h = plan.in_hand;
  const [open, setOpen] = useState<HeldPart | null>(null);
  return (
    <Panel aria-labelledby="safe-h" className="surface-enter flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1 id="safe-h" className="text-section-title">Free to spend</h1>
        <Eyebrow dot={plan.status === "red" ? "red" : plan.status === "yellow" ? "amber" : "emerald"}>
          {plan.period.next_income && plan.period.next_income.arrives !== plan.period.until ? "New budget" : "Payday"} · {shortDate(plan.period.until)}
        </Eyebrow>
      </div>
      <div className="flex flex-wrap items-baseline justify-between gap-x-2 tabular-nums">
        <strong className="font-metric text-[32px] leading-tight">{inr(h.free_paise)}</strong>
        <span className="text-body-md text-muted-foreground">
          {plan.per_week.paise > 0 && <>{inr(plan.per_week.paise)} / week · </>}{days} {days === 1 ? "day" : "days"} left
        </span>
      </div>
      <details className="group border-t border-separator">
        <summary className="flex min-h-11 cursor-pointer list-none flex-wrap items-center gap-x-2 text-body-md [&::-webkit-details-marker]:hidden">
          <span>{inr(h.in_hand_paise)} in hand</span>
          {h.short_paise > 0 && <span className="font-semibold text-accent-red">{inr(h.short_paise)} total shortfall</span>}
          <ChevronDown aria-hidden size={16} className="ml-auto group-open:rotate-180" />
        </summary>
        {h.held.length === 0 && <p className="text-body-sm text-muted-foreground">Nothing set aside.</p>}
        {h.held.map((x, i) => (
          <button
            key={`${x.kind}-${x.ref_id ?? i}`}
            type="button"
            className="flex min-h-11 w-full items-center gap-2 border-t border-separator text-left text-body-md"
            onClick={() => setOpen(x)}
          >
            <span className="font-mono tabular-nums">{inr(x.paise)}</span>
            <span>{heldWords(x)}</span>
            <ChevronRight aria-hidden size={16} className="ml-auto shrink-0" />
          </button>
        ))}
      </details>
      {open && <HeldSheet plan={plan} part={open} onClose={() => setOpen(null)} />}
    </Panel>
  );
}
