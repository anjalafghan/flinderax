import { motion } from "motion/react";

import { Eyebrow, Panel } from "@/components/ui/panel";
import { cn } from "@/utils/cn";

export interface RadarAxis {
  label: string;
  /** 0 to 1, or null when there is nothing to measure yet (drawn at the centre, label greyed). */
  value: number | null;
  /** What the value is, for screen readers and the hover title ("6 of 8 rhythms on track"). */
  says: string;
}

const CX = 100;
const CY = 100;
const R = 70;

const point = (i: number, n: number, r: number) => {
  const a = -Math.PI / 2 + (i * 2 * Math.PI) / n;
  return [CX + r * Math.cos(a), CY + r * Math.sin(a)] as const;
};

/**
 * Life in balance as a radar: one spoke per corner of life, each measured against its own target, so
 * a full shape means every corner is where it should be. Spokes with no data stay at the centre and say so.
 */
export function BalanceRadar({ axes, className }: { axes: RadarAxis[]; className?: string }) {
  const n = axes.length;
  if (n < 3) return null;
  const shape = axes
    .map((a, i) => point(i, n, R * Math.max(0.04, Math.min(1, a.value ?? 0))).join(","))
    .join(" ");
  const measured = axes.filter((a) => a.value !== null);
  const avg = measured.length ? measured.reduce((t, a) => t + (a.value ?? 0), 0) / measured.length : null;

  return (
    <Panel aria-labelledby="radar-h" className={cn("flex flex-col gap-3", className)}>
      <div className="flex items-start justify-between gap-3">
        <Eyebrow dot="emerald" id="radar-h">
          Life in balance
        </Eyebrow>
        {avg !== null && (
          <span className="font-mono text-[13px] font-semibold tabular-nums">{Math.round(avg * 100)}%</span>
        )}
      </div>
      <svg viewBox="0 0 200 200" className="mx-auto block h-48 w-full max-w-[16rem] overflow-visible" role="img" aria-label={axes.map((a) => `${a.label}: ${a.says}`).join("; ")}>
        {[0.33, 0.66, 1].map((f) => (
          <polygon
            key={f}
            points={axes.map((_, i) => point(i, n, R * f).join(",")).join(" ")}
            fill="none"
            stroke="hsl(var(--separator))"
            strokeWidth="1"
          />
        ))}
        {axes.map((_, i) => {
          const [x, y] = point(i, n, R);
          return <line key={i} x1={CX} y1={CY} x2={x} y2={y} stroke="hsl(var(--separator))" strokeWidth="1" />;
        })}
        <motion.polygon
          points={shape}
          fill="hsl(var(--accent-emerald) / 0.18)"
          stroke="hsl(var(--accent-emerald))"
          strokeWidth="2"
          strokeLinejoin="round"
          style={{ transformOrigin: `${CX}px ${CY}px` }}
          initial={{ scale: 0, opacity: 0 }}
          animate={{ scale: 1, opacity: 1 }}
          transition={{ type: "spring", stiffness: 120, damping: 16, delay: 0.2 }}
        />
        {axes.map((a, i) => {
          const [x, y] = point(i, n, R * Math.max(0.04, Math.min(1, a.value ?? 0)));
          return a.value === null ? null : (
            <circle key={a.label} cx={x} cy={y} r="3.5" fill="hsl(var(--accent-emerald))" stroke="hsl(var(--card))" strokeWidth="2">
              <title>{`${a.label}: ${a.says}`}</title>
            </circle>
          );
        })}
        {axes.map((a, i) => {
          const [x, y] = point(i, n, R + 16);
          return (
            <text
              key={a.label}
              x={x}
              y={y}
              textAnchor={Math.abs(x - CX) < 4 ? "middle" : x > CX ? "start" : "end"}
              dominantBaseline="middle"
              className={cn("text-[9px] font-semibold uppercase tracking-[0.06em]", a.value === null ? "fill-muted-foreground/50" : "fill-muted-foreground")}
            >
              {a.label}
            </text>
          );
        })}
      </svg>
    </Panel>
  );
}
