import { useState } from "react";

import { Eyebrow, Kpi, Panel } from "@/components/ui/panel";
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
    <Panel aria-labelledby="safe-h" className="surface-enter flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <Eyebrow dot={plan.status === "red" ? "red" : plan.status === "yellow" ? "amber" : "emerald"}>{plan.period.label ?? "This pay period"}</Eyebrow>
        <h1 id="safe-h" className="m-0 text-section-title text-foreground">
          Free to spend
        </h1>
        <p className="m-0 font-metric text-metric-xl font-bold tabular-nums text-foreground">{inr(h.free_paise)}</p>
        <p data-in-hand className="m-0 text-body-sm text-muted-foreground">
          <span className="font-mono tabular-nums">{inr(h.free_paise)}</span> free to spend ·{" "}
          <span className="font-mono tabular-nums text-foreground">{inr(h.in_hand_paise)}</span> in hand
          {h.held.length > 0 && ": "}
          {h.held.map((x, i) => (
            <span key={`${x.kind}-${x.ref_id ?? i}`}>
              {i > 0 && ", "}
              <button
                type="button"
                className="inline-flex min-h-11 cursor-pointer items-center rounded-sm text-foreground underline decoration-separator underline-offset-4 transition-colors duration-180 ease-state hover:decoration-foreground"
                onClick={() => setOpen(x)}
              >
                <span className="font-mono tabular-nums">{inr(x.paise)}</span> {heldWords(x)}
              </button>
            </span>
          ))}
          {h.short_paise > 0 && (
            <span className="text-accent-red">
              ; <span className="font-mono tabular-nums">{inr(h.short_paise)}</span> short
            </span>
          )}
        </p>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Kpi label="A week" value={inr(plan.per_week.paise)} note="at an even pace" />
        <Kpi label={plan.period.next_income && plan.period.next_income.arrives !== plan.period.until ? "New budget" : "Payday"} value={days === 1 ? "1 day" : `${days} days`} note={`until ${shortDate(plan.period.until)}`} />
      </div>
      {open && <HeldSheet plan={plan} part={open} onClose={() => setOpen(null)} />}
    </Panel>
  );
}
