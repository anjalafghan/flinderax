import { keys, usePlannerMutation, useSurplus } from "@/hooks/usePlanner";
import { SectionHead } from "@/components/ui/panel";
import { dashboardApi } from "@/services/api";
import type { SparePlan } from "@/services/types";
import { formatINR } from "@/utils/money";

/** Spare money already in the reserve, and the job joy gives it: the next yearly bill, then the goals
 * that are behind. Applying it records where the money is meant to go; nothing moves between accounts. */
function ReserveSpare({ plan }: { plan: SparePlan }) {
  const apply = usePlannerMutation(() => dashboardApi.applySpare(plan.spare_paise), [keys.surplus, keys.goals, keys.bills], {
    success: "Done: the plan is recorded",
  });
  return (
    <div className="flex flex-col gap-2">
      <p className="m-0 text-body-sm text-muted-foreground">
        {plan.account_name} holds {formatINR(plan.spare_paise)} beyond what its bills and goals count on. The plan for it:
      </p>
      <ol className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {plan.steps.map((s) => (
          <li key={`${s.kind}-${s.id}`} className="flex flex-col gap-0.5 py-2.5">
            <span className="text-label-md text-foreground">{s.title}</span>
            <span className="text-body-sm text-muted-foreground">{s.why}</span>
          </li>
        ))}
        {plan.kept_paise > 0 && (
          <li className="flex flex-col gap-0.5 py-2.5">
            <span className="text-label-md text-foreground">Keep {formatINR(plan.kept_paise)} as savings</span>
            <span className="text-body-sm text-muted-foreground">No bill is close and no goal is behind for the rest.</span>
          </li>
        )}
      </ol>
      <div>
        <button
          type="button"
          disabled={apply.isPending}
          onClick={() => apply.mutate(undefined)}
          className="rounded-pill border border-separator bg-card px-3 py-1 text-label-sm text-foreground transition-colors duration-180 ease-state hover:border-foreground disabled:opacity-60"
        >
          Apply this plan
        </button>
      </div>
    </div>
  );
}

/** Money the plan doesn't need, and what to do with it, in order. Suggestions only: nothing moves by itself. */
export function SurplusCard() {
  const { data } = useSurplus();
  const spare = data?.reserve?.steps.length ? data.reserve : null;
  if (!data || (!data.suggestions.length && !spare)) return null;
  return (
    <section aria-labelledby="surplus-h" className="flex flex-col gap-3 rounded-card border border-separator bg-card p-4 md:gap-4 md:p-6">
      <SectionHead id="surplus-h" title="Money to spare" note={data.idle_paise > 0 ? formatINR(data.idle_paise) : undefined} />
      {data.idle_paise > 0 && data.suggestions.length > 0 && (
        <p className="m-0 text-body-sm text-muted-foreground">
          {formatINR(data.idle_paise)} is beyond what this pay period needs. Some ideas, in order:
        </p>
      )}
      {data.suggestions.length > 0 && (
        <ol className="m-0 flex list-none flex-col divide-y divide-separator p-0">
          {data.suggestions.map((s) => (
            <li key={s.kind} className="flex flex-col gap-0.5 py-2.5">
              <span className="text-label-md text-foreground">{s.title}</span>
              <span className="text-body-sm text-muted-foreground">{s.why}</span>
            </li>
          ))}
        </ol>
      )}
      {spare && <ReserveSpare plan={spare} />}
    </section>
  );
}
