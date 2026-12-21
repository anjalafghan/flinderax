import { Eyebrow, Panel } from "@/components/ui/panel";
import type { AccountEarmarks, Plan } from "@/services/generated";
import { shortDate } from "../format";
import { Freshness } from "./Freshness";
import { MonthLine } from "./MonthLine";
import { onTrack } from "./usage";

/** The first card on Today: is the month on track, how far is payday, how fresh is the balance, and the month in a sentence. */
export function StatusCard({ plan, bank, updatedAt }: { plan: Plan; bank: AccountEarmarks | undefined; updatedAt: number }) {
  const good = onTrack(plan);
  const calendar = plan.period.next_income && plan.period.next_income.arrives !== plan.period.until;
  const days = plan.period.days_left;
  return (
    <Panel aria-labelledby="status-h" className="surface-enter flex flex-col gap-3">
      <div className="flex items-center justify-between gap-3">
        <h1 id="status-h" className="m-0 text-label-sm">
          <Eyebrow dot={good ? "emerald" : "amber"} className="text-foreground">
            {good ? "On track" : "Review plan"}
          </Eyebrow>
        </h1>
        <span className="text-body-sm text-muted-foreground">
          {calendar ? `New budget on ${shortDate(plan.period.until)}` : `${days} ${days === 1 ? "day" : "days"} to payday · ${shortDate(plan.period.until)}`}
        </span>
      </div>
      <Freshness account={bank} updatedAt={updatedAt} />
      <MonthLine text={plan.month_line} />
    </Panel>
  );
}
