import { Bar, Panel, PillLink, SectionHead } from "@/components/ui/panel";
import type { GoalPlan } from "@/services/generated";
import { inr, monthName } from "./format";

const STATUS: Record<GoalPlan["status"], string> = {
  done: "Done",
  on_track: "On track",
  behind: "Catching up",
  open: "Open",
  skipped: "Skipped this month",
  waiting: "Waiting",
};

/** Every goal this month: what it holds, its share, and when a drawn one is whole again. */
export function Goals({ goals, today }: { goals: GoalPlan[]; today: string }) {
  return (
    <section aria-labelledby="goals-h" className="flex flex-col gap-3">
      <SectionHead id="goals-h" title="Goals" note={goals.length > 0 ? `${goals.length}` : undefined} />
      <div>
        <PillLink to="/money/goals" className="min-h-11">
          {goals.length > 0 ? "Manage goals" : "Add a goal"}
        </PillLink>
      </div>
      <ul className="m-0 grid list-none gap-3 p-0 md:grid-cols-2">
        {goals.map((g) => (
          <Panel as="li" key={g.id} className="flex flex-col gap-2">
            <div className="flex items-baseline justify-between gap-3">
              <h3 className="m-0 text-body-md font-semibold text-foreground">{g.name}</h3>
              <span className="text-label-sm text-muted-foreground">{STATUS[g.status]}</span>
            </div>
            <p className="m-0 font-mono text-body-sm tabular-nums text-foreground">
              {inr(g.saved_paise)} of {inr(g.target_paise)}
              {g.this_month_paise > 0 && <span className="text-muted-foreground"> · {inr(g.this_month_paise)} this month</span>}
            </p>
            <Bar pct={g.target_paise > 0 ? (g.saved_paise / g.target_paise) * 100 : 0} accent={g.status === "done" ? "emerald" : "ink"} />
            {g.back_on_track_by && <p className="m-0 text-body-sm text-foreground">Back on track by {monthName(g.back_on_track_by, today)}</p>}
            {g.status === "behind" && g.reached_by && <p className="m-0 text-body-sm text-muted-foreground">At this pace, reached by {monthName(g.reached_by, today)}</p>}
            {g.fixes.map((f) => (
              <p key={f} className="m-0 text-body-sm text-muted-foreground">
                {f}
              </p>
            ))}
          </Panel>
        ))}
      </ul>
    </section>
  );
}
