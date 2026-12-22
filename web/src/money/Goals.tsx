import { Bar, Panel, PillLink, SectionHead } from "@/components/ui/panel";
import type { FundingOut, GoalPlan } from "@/services/generated";
import { inr, monthName } from "./format";
import { AwaitingLine, ForecastLine } from "./goals/Funding";
import { fundedPct, fundedText, goalAccent } from "./goals/funded";

const STATUS: Record<GoalPlan["status"], string> = {
  done: "Done",
  awaiting_funding: "Not in the bank yet",
  on_track: "On track",
  behind: "Catching up",
  open: "Open",
  skipped: "Skipped this month",
  waiting: "Waiting",
};

/**
 * Every goal this month: what of it is funded, its share, when it is projected fully funded, and
 * when a drawn one is whole again (ruling 2026-12-21-funded-money).
 */
export function Goals({ goals, today, funding }: { goals: GoalPlan[]; today: string; funding: FundingOut | undefined }) {
  return (
    <section aria-labelledby="goals-h" className="flex flex-col gap-3">
      <SectionHead id="goals-h" title="Goals" note={goals.length > 0 ? `${goals.length}` : undefined} />
      <div>
        <PillLink to="/money/goals" className="min-h-11">
          {goals.length > 0 ? "Manage goals" : "Add a goal"}
        </PillLink>
      </div>
      <ul className="m-0 grid list-none gap-3 p-0 md:grid-cols-2">
        {goals.map((g) => {
          // A plan cached offline before funding existed has none: the goal is then left out until it refreshes.
          const f = funding?.goals.find((x) => x.goal_id === g.id);
          if (!f) return null;
          return (
          <Panel as="li" key={g.id} className="flex flex-col gap-2">
            <div className="flex items-baseline justify-between gap-3">
              <h3 className="m-0 text-body-md font-semibold text-foreground">{g.name}</h3>
              <span className="text-label-sm text-muted-foreground">{STATUS[g.status]}</span>
            </div>
            <p className="m-0 font-mono text-body-sm tabular-nums text-foreground">
              {fundedText(f)}
              {g.this_month_paise > 0 && <span className="text-muted-foreground"> · {inr(g.this_month_paise)} this month</span>}
            </p>
            <AwaitingLine f={f} />
            <Bar id={`goal-${g.id}`} pct={fundedPct(f)} accent={goalAccent(g.status, f)} />
            {g.back_on_track_by && <p className="m-0 text-body-sm text-foreground">Back on track by {monthName(g.back_on_track_by, today)}</p>}
            <ForecastLine f={f} />
            {g.fixes.map((x) => (
              <p key={x} className="m-0 text-body-sm text-muted-foreground">
                {x}
              </p>
            ))}
          </Panel>
          );
        })}
      </ul>
    </section>
  );
}
