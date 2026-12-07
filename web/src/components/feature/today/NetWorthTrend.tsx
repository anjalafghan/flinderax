import { useId, useMemo, useState } from "react";

import { Panel } from "@/components/ui/panel";
import { useDashboardHistory } from "@/hooks/usePlanner";
import type { HistoryMonth } from "@/services/types";
import { formatCompactINR, formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

const MONTH = new Intl.DateTimeFormat("en-IN", { month: "short" });
const MONTH_YEAR = new Intl.DateTimeFormat("en-IN", { month: "long", year: "numeric" });
const monthDate = (ym: string) => {
  const [y, m] = ym.split("-").map(Number);
  return new Date(y, m - 1, 1);
};

/** A smooth path through the points (Catmull-Rom as cubic Béziers). */
function smooth(pts: [number, number][]): string {
  if (pts.length < 2) return "";
  let d = `M ${pts[0][0]} ${pts[0][1]}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i - 1] ?? pts[i];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[i + 2] ?? p2;
    const c1 = [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6];
    const c2 = [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6];
    d += ` C ${c1[0]} ${c1[1]}, ${c2[0]} ${c2[1]}, ${p2[0]} ${p2[1]}`;
  }
  return d;
}

/** The two drawings: the wide one (960 across) and the phone's (340 across), each with its own type size. */
const SIZES = {
  wide: { W: 960, H: 175, left: 50, right: 15, top: 20, base: 145, label: 166, font: 11, ticks: 5 },
  phone: { W: 340, H: 135, left: 36, right: 8, top: 14, base: 110, label: 128, font: 9, ticks: 4 },
} as const;

function Chart({
  months,
  size,
  hover,
  setHover,
  className,
}: {
  months: HistoryMonth[];
  size: keyof typeof SIZES;
  hover: number | null;
  setHover: (i: number | null) => void;
  className?: string;
}) {
  const g = SIZES[size];
  const gid = useId().replace(/:/g, "");
  const vals = months.map((m) => m.net_worth_paise);
  const lo = Math.min(...vals);
  const hi = Math.max(...vals);
  const pad = (hi - lo || Math.max(1, Math.abs(hi) * 0.1)) * 0.08;
  const min = lo - pad;
  const max = hi + pad;
  const y = (v: number) => g.top + (1 - (v - min) / (max - min)) * (g.base - g.top);
  const x = (i: number) => g.left + 5 + (i * (g.W - g.left - g.right - 10)) / (months.length - 1);
  const pts = vals.map((v, i) => [x(i), y(v)] as [number, number]);
  const line = smooth(pts);
  const ticks = Array.from({ length: g.ticks }, (_, i) => max - (i * (max - min)) / (g.ticks - 1));
  // Month labels: every month when they fit, else every other one, always the last.
  const step = months.length > (size === "wide" ? 12 : 6) ? 2 : 1;

  const onMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * g.W;
    const i = Math.round(((px - x(0)) / (x(months.length - 1) - x(0))) * (months.length - 1));
    setHover(Math.max(0, Math.min(months.length - 1, i)));
  };

  return (
    <svg
      viewBox={`0 0 ${g.W} ${g.H}`}
      className={cn("w-full touch-none overflow-visible", className)}
      role="img"
      aria-label={`Net worth from ${MONTH_YEAR.format(monthDate(months[0].month))} to ${MONTH_YEAR.format(monthDate(months.at(-1)!.month))}, reaching ${formatWholeINR(vals.at(-1)!)}`}
      onPointerMove={onMove}
      onPointerLeave={() => setHover(null)}
    >
      <defs>
        <linearGradient id={`nw-${gid}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="hsl(var(--accent-red))" stopOpacity="0.45" />
          <stop offset="100%" stopColor="hsl(var(--accent-red))" stopOpacity="0.02" />
        </linearGradient>
      </defs>
      {ticks.map((t) => (
        <g key={t}>
          <line x1={g.left} y1={y(t)} x2={g.W - g.right + 5} y2={y(t)} stroke="hsl(var(--separator))" strokeWidth="1" />
          <text x="0" y={y(t) + 4} fill="hsl(var(--muted-foreground))" fontSize={g.font} fontFamily="Geist Mono">
            {formatCompactINR(t)}
          </text>
        </g>
      ))}
      <path d={`${line} L ${pts.at(-1)![0]} ${g.base} L ${pts[0][0]} ${g.base} Z`} fill={`url(#nw-${gid})`} />
      <path d={line} fill="none" stroke="hsl(var(--accent-red))" strokeWidth={size === "wide" ? 2.75 : 2.5} strokeLinecap="round" />
      {months.map((m, i) => {
        const last = i === months.length - 1;
        if (!last && (months.length - 1 - i) % step !== 0) return null;
        return (
          <text
            key={m.month}
            x={pts[i][0]}
            y={g.label}
            textAnchor={last ? "end" : i === 0 ? "start" : "middle"}
            fill={last ? "hsl(var(--foreground))" : "hsl(var(--muted-foreground))"}
            fontSize={g.font}
            fontWeight={last ? 600 : 400}
            fontFamily="Instrument Sans"
          >
            {MONTH.format(monthDate(m.month))}
          </text>
        );
      })}
      {hover !== null && (
        <>
          <line x1={pts[hover][0]} x2={pts[hover][0]} y1={g.top} y2={g.base} stroke="hsl(var(--muted-foreground))" strokeDasharray="3 3" />
          <circle cx={pts[hover][0]} cy={pts[hover][1]} r="4.5" fill="hsl(var(--accent-red))" stroke="hsl(var(--card))" strokeWidth="2" />
        </>
      )}
    </svg>
  );
}

/**
 * Net worth over the last year: one red line over a red wash, the scale on the left and the months
 * under it, the month's figure under the pointer. Hidden until there are two months to compare.
 */
export function NetWorthTrend({ className }: { className?: string }) {
  const { data } = useDashboardHistory(12);
  const months = useMemo(() => data?.months ?? [], [data]);
  const [hover, setHover] = useState<number | null>(null);
  if (months.length < 2) return null;

  const latest = months[months.length - 1];
  const change = latest.net_worth_paise - months[0].net_worth_paise;
  const shown = hover === null ? null : months[hover];

  return (
    <Panel aria-labelledby="nw-h" className={cn("flex flex-col gap-3 md:gap-4", className)}>
      <div className="flex items-start justify-between gap-2 md:items-center md:gap-4">
        <div>
          <h3 id="nw-h" className="m-0 text-card-title text-foreground">
            Net worth
          </h3>
          <p className="m-0 text-body-sm text-muted-foreground">
            {shown ? (
              <>
                {MONTH_YEAR.format(monthDate(shown.month))} ·{" "}
                <span className="font-mono text-foreground">{formatWholeINR(shown.net_worth_paise)}</span>
              </>
            ) : (
              `${formatWholeINR(latest.net_worth_paise)} total · over ${months.length} months`
            )}
          </p>
        </div>
        {change !== 0 && (
          <span className="shrink-0 rounded-pill border border-separator bg-raised px-2.5 py-1 font-mono text-label-sm tabular-nums text-shade-3 md:px-3">
            {change > 0 ? "+" : "−"}
            {formatWholeINR(Math.abs(change))} {change > 0 ? "up" : "down"}
          </span>
        )}
      </div>
      <Chart months={months} size="wide" hover={hover} setHover={setHover} className="h-44 max-md:hidden" />
      <Chart months={months} size="phone" hover={hover} setHover={setHover} className="h-36 md:hidden" />
    </Panel>
  );
}
