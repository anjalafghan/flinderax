import { useState } from "react";
import { motion } from "motion/react";

import { Eyebrow, Panel } from "@/components/ui/panel";
import { ACCENT, ACCENT_VAR, type Accent } from "@/components/ui/accent";
import type { MonthStep } from "@/services/types";
import { formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

/** Each step of the month keeps one colour: its pillar's, or a grey. */
const COLOR: Record<MonthStep["key"], Accent> = {
  save: "emerald",
  invest: "blue",
  needs: "ink",
  wants: "amber",
  dates: "red",
  cards: "muted",
  spend: "muted",
};

const R = 42;
const C = 2 * Math.PI * R;
/** A 2px gap between segments, in the ring's units (the ring is drawn 100 wide). */
const GAP = 1.6;

/**
 * Where this month's pay goes, step by step, as a ring with the list beside it. The list names every
 * segment, so colour never carries the meaning alone. Hovering a row or a segment brings it forward.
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

  return (
    <Panel aria-labelledby="split-h" className={cn("flex flex-col gap-4", className)}>
      <Eyebrow dot="ink" id="split-h">
        Plan split
      </Eyebrow>
      <div className="flex items-center gap-5">
        <div className="relative h-32 w-32 shrink-0">
          <svg viewBox="0 0 100 100" className="h-full w-full -rotate-90" role="img" aria-label="This month's plan by step">
            <circle cx="50" cy="50" r={R} fill="none" stroke="hsl(var(--raised))" strokeWidth="9" />
            {arcs.map(({ s, len, offset: o }, i) => (
              <motion.circle
                key={s.key}
                cx="50"
                cy="50"
                r={R}
                fill="none"
                stroke={ACCENT_VAR[COLOR[s.key]]}
                strokeWidth={hot === s.key ? 11 : 9}
                strokeLinecap="butt"
                strokeDashoffset={-o}
                initial={{ strokeDasharray: `0 ${C}` }}
                animate={{ strokeDasharray: `${len} ${C}`, opacity: hot && hot !== s.key ? 0.35 : 1 }}
                transition={{ duration: 0.7, delay: 0.1 * i, ease: "easeOut" }}
                onPointerEnter={() => setHot(s.key)}
                onPointerLeave={() => setHot(null)}
              />
            ))}
          </svg>
          <div className="pointer-events-none absolute inset-0 grid place-items-center text-center">
            <span className="flex flex-col items-center leading-tight">
              <span className="font-mono text-[13px] font-semibold tabular-nums">
                {formatWholeINR(focus ? focus.amount_paise : total)}
              </span>
              <span className="text-[11px] text-muted-foreground">{focus ? focus.title : "this month"}</span>
            </span>
          </div>
        </div>
        <ul className="m-0 flex min-w-0 flex-1 list-none flex-col gap-1.5 p-0">
          {parts.map((s) => (
            <li
              key={s.key}
              onPointerEnter={() => setHot(s.key)}
              onPointerLeave={() => setHot(null)}
              className={cn(
                "flex items-center gap-2 rounded-md text-[12px] transition-opacity",
                hot && hot !== s.key && "opacity-45",
              )}
            >
              <span aria-hidden className={cn("h-2 w-2 shrink-0 rounded-full", ACCENT[COLOR[s.key]])} />
              <span className="min-w-0 flex-1 truncate text-muted-foreground">{s.title}</span>
              <span className="font-mono font-semibold tabular-nums">{Math.round((s.amount_paise / total) * 100)}%</span>
            </li>
          ))}
        </ul>
      </div>
    </Panel>
  );
}
