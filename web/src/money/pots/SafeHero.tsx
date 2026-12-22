import { Eyebrow, Panel } from "@/components/ui/panel";
import type { Plan } from "@/services/generated";
import { inr, shortDate } from "../format";
import { RollingMoney } from "@/motion/RollingMoney";
import { useFrom } from "@/motion/useFrom";
import { Afford } from "../wants/Afford";

const DAY = 86_400_000;
const days = (a: string, b: string) => Math.max(1, Math.round((Date.parse(b) - Date.parse(a)) / DAY));
const signed = (paise: number) => (paise < 0 ? `− ${inr(-paise)}` : inr(paise));
const CIRCLE = 2 * Math.PI * 50;

/** The one card for this figure, on Today and on Money (`title` is the page's own heading there): safe to spend until payday as one total, the days-left ring, a day and a week, the pay-period bar and the working. */
export function SafeHero({ plan, title: Title = "h2", children }: { plan: Plan; title?: "h1" | "h2"; children?: React.ReactNode }) {
  const { start, until, days_left } = plan.period;
  const total = days(start, until);
  const left = Math.min(Math.max(days_left, 0), total);
  const elapsed = total - left;
  const how = plan.safe_to_spend.how;
  const ring = useFrom("safe-ring", (left / total) * CIRCLE);
  const good = !plan.daily && plan.status !== "red";
  return (
    <Panel aria-labelledby="safe-h" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <Title id="safe-h" className="m-0">
            <Eyebrow dot={good ? "emerald" : "red"}>Safe to spend</Eyebrow>
          </Title>
          <p className="m-0 font-metric text-[40px] font-bold leading-[44px] tracking-tight tabular-nums text-foreground max-sm:text-[clamp(26px,8vw,36px)]"><RollingMoney id="safe" paise={plan.safe_to_spend.paise} /></p>
          <p className="m-0 text-body-sm text-muted-foreground">in total, until {shortDate(until)}</p>
        </div>
        <div className="relative h-20 w-20 shrink-0" role="img" aria-label={`${left} of ${total} days left`}>
          <svg viewBox="0 0 120 120" className="h-full w-full -rotate-90" aria-hidden>
            <circle cx="60" cy="60" r="50" fill="none" strokeWidth="10" className="stroke-raised" />
            <circle
              cx="60"
              cy="60"
              r="50"
              fill="none"
              strokeWidth="10"
              strokeLinecap="round"
              className="slide-to stroke-foreground"
              strokeDasharray={`${ring} ${CIRCLE}`}
            />
          </svg>
          <div className="absolute inset-0 flex flex-col items-center justify-center">
            <span className="font-metric text-card-title font-bold tabular-nums">{left}</span>
            <span className="text-[11px] leading-[14px] text-muted-foreground">{left === 1 ? "day left" : "days left"}</span>
          </div>
        </div>
      </div>
      {(plan.pots.myself.per_day_paise > 0 || plan.per_week.paise > 0) && (
        <div className="flex flex-wrap justify-between gap-2 rounded-input bg-raised p-3 text-body-md tabular-nums">
          <span><strong>{inr(plan.pots.myself.per_day_paise)}</strong> / day</span>
          <span><strong>{inr(plan.per_week.paise)}</strong> / week</span>
        </div>
      )}
      {plan.safe_to_spend.paise > 0 && !plan.daily && (
        <p className="m-0 text-body-md text-foreground">You can spend all of it. Bills, savings and Dates are already taken out.</p>
      )}
      <div className="flex flex-wrap gap-2">
        <Afford />
      </div>
      {children}
      <details className="group border-t border-separator">
        <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between text-label-md text-foreground">
          How it adds up
          <span className="text-body-sm font-normal text-muted-foreground group-open:hidden">Show</span>
          <span className="hidden text-body-sm font-normal text-muted-foreground group-open:inline">Hide</span>
        </summary>
        <div className="flex flex-col gap-2">
          <span
            role="progressbar"
            aria-label="Pay period"
            aria-valuenow={elapsed}
            aria-valuemin={0}
            aria-valuemax={total}
            aria-valuetext={`Day ${elapsed} of ${total}`}
            className="block h-1.5 overflow-hidden rounded-pill bg-raised"
          >
            <span className="block h-full rounded-pill bg-foreground" style={{ width: `${(elapsed / total) * 100}%` }} />
          </span>
          <span className="flex justify-between text-body-sm text-muted-foreground">
            <span>{shortDate(start)}</span>
            <span>
              Day {elapsed} of {total}
            </span>
            <span>{shortDate(until)}</span>
          </span>
        </div>
        <ul className="m-0 flex list-none flex-col p-0">
          {how.terms.map((t, i) => (
            <li key={i} className="flex items-baseline justify-between gap-3 border-t border-separator py-2.5">
              <span className="text-body-md text-foreground">{t.label}</span>
              <span className="whitespace-nowrap font-mono text-mono-md tabular-nums">{signed(t.paise)}</span>
            </li>
          ))}
          <li className="flex items-baseline justify-between gap-3 border-t border-separator pt-3">
            <span className="text-card-title text-foreground">{how.result_label}</span>
            <span className="whitespace-nowrap font-mono text-metric-md tabular-nums">{inr(how.result_paise)}</span>
          </li>
        </ul>
      </details>
    </Panel>
  );
}
