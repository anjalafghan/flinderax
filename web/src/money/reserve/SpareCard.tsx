import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { inr } from "../format";
import { useApplySpare, useSurplus } from "./api";

/**
 * Spare money already in the reserve and the job the server gives it: the next yearly bill, then the
 * goals that are behind. Applying records where it is meant to go; nothing moves between accounts.
 */
export function SpareCard() {
  const { data } = useSurplus();
  const apply = useApplySpare();
  const plan = data?.reserve;
  if (!plan || plan.steps.length === 0) return null;
  return (
    <Panel aria-labelledby="spare-h" className="flex flex-col gap-3">
      <SectionHead id="spare-h" title={`Spare money in ${plan.account_name}`} note={<span className="font-mono tabular-nums">{inr(plan.spare_paise)}</span>} />
      <p className="m-0 text-body-sm text-muted-foreground">Beyond what its bills and goals count on. The plan for it:</p>
      <ol className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {plan.steps.map((s) => (
          <li key={`${s.kind}-${s.id}`} className="flex flex-col gap-0.5 py-2.5">
            <span className="text-body-md text-foreground">{s.title}</span>
            <span className="text-body-sm text-muted-foreground">{s.why}</span>
          </li>
        ))}
        {plan.kept_paise > 0 && (
          <li className="flex flex-col gap-0.5 py-2.5">
            <span className="text-body-md text-foreground">Keep {inr(plan.kept_paise)} as savings</span>
            <span className="text-body-sm text-muted-foreground">No bill is close and no goal is behind for the rest.</span>
          </li>
        )}
      </ol>
      <div className="flex flex-wrap items-center gap-3">
        <button type="button" className={pillClass} disabled={apply.isPending} onClick={() => apply.submit({ spare_paise: plan.spare_paise })}>
          Apply this plan
        </button>
        <span className="text-body-sm text-muted-foreground">Nothing moves between accounts.</span>
      </div>
      {apply.error && <p className="m-0 text-body-sm text-accent-red">{apply.error.message}</p>}
    </Panel>
  );
}
