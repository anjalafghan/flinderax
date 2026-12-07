import { Eyebrow, Panel, PillLink } from "@/components/ui/panel";
import { useInsights } from "@/services/insights";
import { formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

/**
 * Spending to payday as a range: the low and high ends of what past months say, the likely figure
 * marked, and what is safe to spend beside it for scale. Hidden until there is enough history.
 */
export function ForecastCard({ safePaise, className }: { safePaise: number; className?: string }) {
  const { data } = useInsights();
  const p = data?.spend_to_payday;
  if (!p) return null;

  const top = Math.max(p.p90_paise, safePaise, 1) * 1.08;
  const at = (v: number) => `${(Math.max(0, v) / top) * 100}%`;
  const over = p.p50_paise > safePaise;

  return (
    <Panel aria-labelledby="fc-h" className={cn("flex flex-col gap-5", className)}>
      <div className="flex items-start justify-between gap-3">
        <div className="flex flex-col gap-2">
          <Eyebrow dot="blue" id="fc-h">
            Spend forecast
          </Eyebrow>
          <p className="m-0 font-metric text-[28px] font-semibold leading-none tabular-nums">
            {formatWholeINR(p.p50_paise)}
          </p>
          <p className="m-0 text-[13px] text-muted-foreground">
            Likely spending over the next {p.days} {p.days === 1 ? "day" : "days"},{" "}
            {over ? (
              <span className="font-semibold text-over">more than is safe to spend</span>
            ) : (
              <span className="font-semibold text-good">within what is safe</span>
            )}
            .
          </p>
        </div>
        <PillLink to="/money" className="max-sm:hidden">
          Insights
        </PillLink>
      </div>

      <div
        className="relative h-10"
        role="img"
        aria-label={`Between ${formatWholeINR(p.p10_paise)} and ${formatWholeINR(p.p90_paise)}, likely ${formatWholeINR(p.p50_paise)}; safe to spend ${formatWholeINR(safePaise)}`}
      >
        <span className="absolute inset-x-0 top-4 h-2 rounded-full bg-raised" />
        <span
          className="absolute top-4 h-2 rounded-full bg-accent-blue/35"
          style={{ left: at(p.p10_paise), width: `calc(${at(p.p90_paise)} - ${at(p.p10_paise)})` }}
        />
        <span
          className="absolute top-2.5 h-5 w-1 -translate-x-1/2 rounded-full bg-accent-blue ring-2 ring-card"
          style={{ left: at(p.p50_paise) }}
        />
        <span className="absolute top-1 h-8 w-px -translate-x-1/2 border-l border-dashed border-foreground" style={{ left: at(safePaise) }} />
        <span
          className="absolute -top-1 -translate-x-1/2 whitespace-nowrap font-mono text-[10px] uppercase tracking-[0.06em] text-muted-foreground"
          style={{ left: at(safePaise) }}
        >
          Safe
        </span>
      </div>

      <dl className="m-0 grid grid-cols-3 gap-2">
        {[
          ["Low", p.p10_paise],
          ["Likely", p.p50_paise],
          ["High", p.p90_paise],
        ].map(([label, v]) => (
          <div key={label} className="flex flex-col gap-1 rounded-xl border border-separator bg-raised/50 px-3 py-2.5">
            <dt className="eyebrow">{label}</dt>
            <dd className="m-0 font-mono text-[14px] font-semibold tabular-nums">{formatWholeINR(v as number)}</dd>
          </div>
        ))}
      </dl>
    </Panel>
  );
}
