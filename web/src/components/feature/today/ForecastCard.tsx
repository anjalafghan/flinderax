import { Eyebrow, Panel, PillLink } from "@/components/ui/panel";
import { useInsights } from "@/services/insights";
import { formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

/**
 * Spending to payday as a range: "Between ₹29,176 and ₹97,460 likely to go before payday", with the
 * likely figure as the filled share of the bar. Hidden until there is enough history.
 */
export function ForecastCard({ className }: { safePaise?: number; className?: string }) {
  const { data } = useInsights();
  const p = data?.spend_to_payday;
  if (!p) return null;
  const span = Math.max(1, p.p90_paise - p.p10_paise);
  const likely = ((p.p50_paise - p.p10_paise) / span) * 100;
  const days = `${p.days} ${p.days === 1 ? "day" : "days"}`;

  return (
    <Panel aria-labelledby="fc-h" className={cn("flex flex-col justify-between gap-3 md:gap-4", className)}>
      <div className="flex items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <Eyebrow id="fc-h">Spend forecast · {days}</Eyebrow>
          <p className="m-0 text-pretty text-body-md text-foreground">
            Between <span className="font-mono font-semibold tabular-nums">{formatWholeINR(p.p10_paise)}</span> and{" "}
            <span className="font-mono font-semibold tabular-nums">{formatWholeINR(p.p90_paise)}</span> likely to go
            before payday in {days}.
          </p>
        </div>
        <PillLink to="/money#insights">Insights</PillLink>
      </div>
      <div className="flex flex-col gap-1.5">
        <div
          role="img"
          aria-label={`Most likely ${formatWholeINR(p.p50_paise)}`}
          className="relative h-2 overflow-hidden rounded-pill bg-raised"
        >
          <div className="h-full rounded-pill bg-accent-blue" style={{ width: `${Math.max(4, Math.min(100, likely))}%` }} />
        </div>
        <div className="flex justify-between font-mono text-body-sm tabular-nums text-muted-foreground">
          <span>Low {formatWholeINR(p.p10_paise)}</span>
          <span>High {formatWholeINR(p.p90_paise)}</span>
        </div>
      </div>
    </Panel>
  );
}
