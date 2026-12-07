import { useId, useMemo, useState } from "react";
import { motion } from "motion/react";

import { NumberTicker } from "@/components/magicui/number-ticker";
import { Eyebrow, Panel, PillLink } from "@/components/ui/panel";
import { useDashboardHistory } from "@/hooks/usePlanner";
import { formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

const W = 640;
const H = 180;
const PAD_T = 12;
const PAD_B = 8;

const MONTH = new Intl.DateTimeFormat("en-IN", { month: "short" });
const MONTH_YEAR = new Intl.DateTimeFormat("en-IN", { month: "long", year: "numeric" });
const monthDate = (ym: string) => {
  const [y, m] = ym.split("-").map(Number);
  return new Date(y, m - 1, 1);
};

/** A smooth path through the points (Catmull-Rom as cubic Béziers). */
function smooth(pts: [number, number][]): string {
  if (pts.length < 2) return "";
  let d = `M${pts[0][0]},${pts[0][1]}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i - 1] ?? pts[i];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[i + 2] ?? p2;
    const c1 = [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6];
    const c2 = [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6];
    d += ` C${c1[0]},${c1[1]} ${c2[0]},${c2[1]} ${p2[0]},${p2[1]}`;
  }
  return d;
}

/**
 * Net worth over the last year: one red line with a faint fill, drawn in on arrival, with a crosshair
 * and the month's figure under the pointer. Hidden until there are two months to compare.
 */
export function NetWorthTrend({ className }: { className?: string }) {
  const { data } = useDashboardHistory(12);
  const months = useMemo(() => data?.months ?? [], [data]);
  const [hover, setHover] = useState<number | null>(null);
  const gid = useId().replace(/:/g, "");

  const geo = useMemo(() => {
    if (months.length < 2) return null;
    const vals = months.map((m) => m.net_worth_paise);
    const min = Math.min(...vals);
    const max = Math.max(...vals);
    const span = max - min || Math.max(1, Math.abs(max) * 0.1);
    const pts = vals.map(
      (v, i) => [(i * W) / (vals.length - 1), PAD_T + (1 - (v - min) / span) * (H - PAD_T - PAD_B)] as [number, number],
    );
    const line = smooth(pts);
    return { pts, line, area: `${line} L${W},${H} L0,${H} Z` };
  }, [months]);

  if (!geo) return null;
  const latest = months[months.length - 1];
  const change = latest.net_worth_paise - months[0].net_worth_paise;
  const shown = hover === null ? null : months[hover];

  const onMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * W;
    setHover(Math.max(0, Math.min(months.length - 1, Math.round((x / W) * (months.length - 1)))));
  };

  return (
    <Panel aria-labelledby="nw-h" className={cn("flex flex-col gap-4", className)}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-2">
          <Eyebrow dot="red" id="nw-h">
            Net worth
          </Eyebrow>
          <p className="m-0 font-metric text-[32px] font-semibold leading-none tabular-nums md:text-[36px]">
            <span className="sr-only">{formatWholeINR(latest.net_worth_paise)}</span>
            <NumberTicker aria-hidden value={latest.net_worth_paise} format={(n) => formatWholeINR(Math.round(n))} />
          </p>
          <p className="m-0 text-[13px] text-muted-foreground">
            {change === 0
              ? `Steady over ${months.length} months`
              : `${change > 0 ? "Up" : "Down"} ${formatWholeINR(Math.abs(change))} over ${months.length} months`}
          </p>
        </div>
        <PillLink to="/money">Open Money</PillLink>
      </div>

      <div className="relative">
        <svg
          viewBox={`0 0 ${W} ${H}`}
          preserveAspectRatio="none"
          className="block h-40 w-full touch-none overflow-visible md:h-44"
          role="img"
          aria-label={`Net worth from ${MONTH_YEAR.format(monthDate(months[0].month))} to ${MONTH_YEAR.format(monthDate(latest.month))}`}
          onPointerMove={onMove}
          onPointerLeave={() => setHover(null)}
        >
          <defs>
            <linearGradient id={`nw-${gid}`} x1="0" x2="0" y1="0" y2="1">
              <stop offset="0%" stopColor="hsl(var(--accent-red))" stopOpacity="0.28" />
              <stop offset="100%" stopColor="hsl(var(--accent-red))" stopOpacity="0" />
            </linearGradient>
          </defs>
          {[0.25, 0.5, 0.75].map((f) => (
            <line key={f} x1="0" x2={W} y1={H * f} y2={H * f} stroke="hsl(var(--separator))" strokeWidth="1" vectorEffect="non-scaling-stroke" />
          ))}
          <motion.path
            d={geo.area}
            fill={`url(#nw-${gid})`}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.8, delay: 0.5 }}
          />
          <motion.path
            d={geo.line}
            fill="none"
            stroke="hsl(var(--accent-red))"
            strokeWidth="2"
            strokeLinecap="round"
            vectorEffect="non-scaling-stroke"
            initial={{ pathLength: 0 }}
            animate={{ pathLength: 1 }}
            transition={{ duration: 1.2, ease: "easeOut" }}
          />
          {hover !== null && (
            <line
              x1={geo.pts[hover][0]}
              x2={geo.pts[hover][0]}
              y1="0"
              y2={H}
              stroke="hsl(var(--muted-foreground))"
              strokeWidth="1"
              strokeDasharray="3 3"
              vectorEffect="non-scaling-stroke"
            />
          )}
        </svg>
        {/* Dots sit outside the stretched SVG so they stay round. */}
        {(hover === null ? [months.length - 1] : [hover]).map((i) => (
          <span
            key={i}
            aria-hidden
            className="pointer-events-none absolute h-2.5 w-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-card bg-accent-red"
            style={{ left: `${(geo.pts[i][0] / W) * 100}%`, top: `${(geo.pts[i][1] / H) * 100}%` }}
          />
        ))}
        {shown && hover !== null && (
          <div
            className="pointer-events-none absolute top-0 z-10 -translate-x-1/2 -translate-y-full whitespace-nowrap rounded-lg border border-separator bg-card px-2.5 py-1.5 text-[12px] shadow-sm"
            style={{ left: `${Math.min(88, Math.max(12, (geo.pts[hover][0] / W) * 100))}%` }}
          >
            <span className="text-muted-foreground">{MONTH_YEAR.format(monthDate(shown.month))}</span>{" "}
            <span className="font-mono font-semibold tabular-nums">{formatWholeINR(shown.net_worth_paise)}</span>
          </div>
        )}
      </div>
      <div className="flex justify-between font-mono text-[10px] uppercase tracking-[0.06em] text-muted-foreground" aria-hidden>
        {months.map((m, i) => (
          <span key={m.month} className={cn(i % 2 === 1 && months.length > 7 && "max-sm:invisible")}>
            {MONTH.format(monthDate(m.month))}
          </span>
        ))}
      </div>
    </Panel>
  );
}
