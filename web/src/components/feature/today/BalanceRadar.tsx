import { Radar } from "lucide-react";

import { Panel } from "@/components/ui/panel";
import { cn } from "@/utils/cn";

export interface RadarAxis {
  label: string;
  /** 0 to 1, or null when there is nothing to measure yet (drawn near the centre). */
  value: number | null;
  /** The short reading beside the label on the chart ("5/12", "96%"). */
  short: string;
  /** What the value is, for screen readers and the hover title ("6 of 8 rhythms on track"). */
  says: string;
}

const CX = 120;
const CY = 77;
const R = 53;

const point = (i: number, n: number, r: number) => {
  const a = -Math.PI / 2 + (i * 2 * Math.PI) / n;
  return [CX + r * Math.cos(a), CY + r * Math.sin(a)] as const;
};

/**
 * Life in balance as a radar (one blue shape on two hexagon rings): one spoke per corner of life,
 * each measured against its own target, so a full shape means every corner is where it should be.
 */
export function BalanceRadar({ axes, className }: { axes: RadarAxis[]; className?: string }) {
  const n = axes.length;
  if (n < 3) return null;
  const ring = (f: number) => axes.map((_, i) => point(i, n, R * f).join(",")).join(" ");
  const shape = axes.map((a, i) => point(i, n, R * Math.max(0.08, Math.min(1, a.value ?? 0))).join(",")).join(" ");

  return (
    <Panel aria-labelledby="radar-h" className={cn("flex flex-col justify-between gap-2 md:gap-4", className)}>
      <div className="flex items-center justify-between">
        <h3 id="radar-h" className="m-0 text-card-title text-foreground">
          Life in balance
        </h3>
        <Radar className="h-[18px] w-[18px] text-muted-foreground" aria-hidden />
      </div>
      <svg
        viewBox="0 0 240 165"
        className="h-40 w-full"
        role="img"
        aria-label={`Life in balance: ${axes.map((a) => `${a.label}, ${a.says}`).join("; ")}`}
      >
        <polygon points={ring(1)} fill="none" stroke="hsl(var(--separator))" strokeWidth="1" />
        <polygon points={ring(0.52)} fill="none" stroke="hsl(var(--separator))" strokeWidth="1" />
        {axes.map((_, i) => {
          const [x, y] = point(i, n, R);
          return <line key={i} x1={CX} y1={CY} x2={x} y2={y} stroke="hsl(var(--separator))" strokeWidth="1" />;
        })}
        <polygon
          points={shape}
          fill="hsl(var(--accent-blue))"
          fillOpacity="0.28"
          stroke="hsl(var(--accent-blue))"
          strokeWidth="2.25"
          strokeLinejoin="round"
        />
        {axes.map((a, i) => {
          const [x, y] = point(i, n, R + 10);
          const anchor = Math.abs(x - CX) < 4 ? "middle" : x > CX ? "start" : "end";
          const dy = Math.abs(x - CX) < 4 ? (y < CY ? -2 : 10) : 4;
          return (
            <text
              key={a.label}
              x={x}
              y={y + dy}
              textAnchor={anchor}
              fill={a.value === null ? "hsl(var(--muted-foreground))" : "hsl(var(--foreground))"}
              fillOpacity={a.value === null ? 0.7 : 1}
              fontSize="10"
              fontFamily="Instrument Sans"
            >
              <title>{a.says}</title>
              {a.label} {a.short}
            </text>
          );
        })}
      </svg>
    </Panel>
  );
}
