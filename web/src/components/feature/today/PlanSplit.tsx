import { useState } from "react";

import { Panel } from "@/components/ui/panel";
import { ACCENT, ACCENT_VAR, type Accent } from "@/components/ui/accent";
import type { MonthStep } from "@/services/types";
import { formatCompactINR, formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

/** Each step of the month keeps one colour: invest emerald, spend blue, dates red, needs the hairline grey. */
const COLOR: Record<MonthStep["key"], Accent> = {
  invest: "emerald",
  spend: "blue",
  dates: "red",
  needs: "line",
  save: "shade",
  wants: "muted",
  cards: "ink",
};

const R = 46;
const C = 2 * Math.PI * R;
/** Room between segments, so the round ends don't run into each other. */
const GAP = 6;

/**
 * Where this month's pay goes, step by step: a ring with the total in the middle and a legend with
 * each amount. The legend names every segment, so colour never carries the meaning alone. Hovering
 * a row or a segment puts its amount in the middle.
 */
export function PlanSplit({ steps, className }: { steps: MonthStep[]; className?: string }) {
  const [hot, setHot] = useState<string | null>(null);
  const parts = steps.filter((s) => s.amount_paise > 0);
  const total = parts.reduce((a, s) => a + s.amount_paise, 0);
  if (!parts.length || total <= 0) return null;

  const lens = parts.map((s) => (s.amount_paise / total) * C);
  const arcs = parts.map((s, i) => ({
    s,
    len: Math.max(0.5, lens[i] - (parts.length > 1 ? GAP : 0)),
    offset: lens.slice(0, i).reduce((a, l) => a + l, 0),
  }));
  const focus = parts.find((s) => s.key === hot);
  const month = new Date().toLocaleDateString("en-GB", { month: "long" });

  return (
    <Panel aria-labelledby="split-h" className={cn("flex flex-col justify-between gap-3 md:gap-4", className)}>
      <h3 id="split-h" className="m-0 text-card-title text-foreground">
        {month} plan split
      </h3>
      <div className="flex items-center justify-between gap-4">
        <div className="relative h-28 w-28 shrink-0 md:h-32 md:w-32">
          <svg viewBox="0 0 120 120" className="h-full w-full -rotate-90" role="img" aria-label="This month's plan by step">
            <circle cx="60" cy="60" r={R} fill="none" stroke="hsl(var(--separator))" strokeWidth="10" />
            {arcs.map(({ s, len, offset }) => (
              <circle
                key={s.key}
                cx="60"
                cy="60"
                r={R}
                fill="none"
                stroke={ACCENT_VAR[COLOR[s.key]]}
                strokeWidth="10"
                strokeLinecap="round"
                strokeDasharray={`${len} ${C}`}
                strokeDashoffset={-offset}
                opacity={hot && hot !== s.key ? 0.35 : 1}
                className="transition-opacity duration-180 ease-state"
                onPointerEnter={() => setHot(s.key)}
                onPointerLeave={() => setHot(null)}
              />
            ))}
          </svg>
          <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
            <span className="text-body-sm text-muted-foreground">{focus ? focus.title : "Total"}</span>
            <span className="font-mono text-metric-md tabular-nums text-foreground">
              {formatCompactINR(focus ? focus.amount_paise : total)}
            </span>
          </div>
        </div>
        <ul className="m-0 flex min-w-0 flex-1 list-none flex-col gap-2 p-0 md:gap-3">
          {parts.map((s) => (
            <li
              key={s.key}
              onPointerEnter={() => setHot(s.key)}
              onPointerLeave={() => setHot(null)}
              className={cn(
                "flex items-center justify-between gap-2 text-body-sm transition-opacity duration-180 ease-state",
                hot && hot !== s.key && "opacity-45",
              )}
            >
              <span className="flex min-w-0 items-center gap-2 text-foreground">
                <span aria-hidden className={cn("h-2 w-2 shrink-0 rounded-pill", ACCENT[COLOR[s.key]])} />
                <span className="truncate">{s.title}</span>
              </span>
              <span className="font-mono tabular-nums text-muted-foreground" title={formatWholeINR(s.amount_paise)}>
                {formatCompactINR(s.amount_paise)}
              </span>
            </li>
          ))}
        </ul>
      </div>
    </Panel>
  );
}
