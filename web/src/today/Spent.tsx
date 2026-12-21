import { inr, shortDate } from "@/money/format";
import type { Plan } from "@/services/generated";

/** "Spent ₹X since 30 Nov": the plan's own figures, nothing added up here. */
export function Spent({ plan }: { plan: Plan }) {
  if (!plan.spending.tracked) return null;
  return (
    <p className="m-0 text-body-md text-muted-foreground">
      Spent <span className="font-mono tabular-nums text-foreground">{inr(plan.spending.spent_paise)}</span> since {shortDate(plan.period.start)}
    </p>
  );
}
