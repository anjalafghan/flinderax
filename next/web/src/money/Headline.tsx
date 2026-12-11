import { Eyebrow, Kpi, Panel } from "@/components/ui/panel";
import type { Plan } from "@/services/generated";
import { HowLine } from "./HowLine";
import { inr, shortDate } from "./format";

/** Safe to spend, the sum that makes it, a week's worth, and how far payday is. */
export function Headline({ plan }: { plan: Plan }) {
  const days = plan.period.days_left;
  return (
    <Panel aria-labelledby="safe-h" className="surface-enter flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <Eyebrow dot={plan.status === "red" ? "red" : plan.status === "yellow" ? "amber" : "emerald"}>{plan.period.label ?? "This pay period"}</Eyebrow>
        <h1 id="safe-h" className="m-0 text-section-title text-foreground">
          Safe to spend
        </h1>
        <p className="m-0 font-metric text-metric-xl font-bold tabular-nums text-foreground">{inr(plan.safe_to_spend.paise)}</p>
        <HowLine how={plan.safe_to_spend.how} />
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Kpi label="A week" value={inr(plan.per_week.paise)} note="at an even pace" />
        <Kpi label="Payday" value={days === 1 ? "1 day" : `${days} days`} note={`until ${shortDate(plan.period.until)}`} />
      </div>
    </Panel>
  );
}
