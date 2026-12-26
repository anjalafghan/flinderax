import { useCheer } from "@/motion/useCheer";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { BudgetList } from "../BudgetList";
import { Sheet } from "@/components/ui/sheet";
import { GoalSheet } from "./GoalSheet";
import { Bar, Kpi, Panel, SectionHead } from "@/components/ui/panel";
import type { ArchivedGoal, GoalOut, GoalsOut } from "@/services/generated";
import { localDay } from "@/utils/day";
import { usePlan } from "../api";
import { inr, monthName } from "../format";
import { useArchivedGoals, useGoals } from "./api";
import { AwaitingLine, ForecastLine, FundingGaps } from "./Funding";
import { ChevronDown } from "lucide-react";
import { fundedPct, goalAccent, fundedText } from "./funded";
import { GoalForm } from "./GoalForm";

/** "₹40,000 of ₹1,20,000 saved · ₹20,000 a month". */
function goalLine(g: GoalOut): string {
  return g.this_month_paise > 0 ? `${fundedText(g.funding)} · ${inr(g.this_month_paise)} a month` : fundedText(g.funding);
}

function GoalItem({ goal, today, onEdit }: { goal: GoalOut; today: string; onEdit: () => void }) {
  const skipped = goal.status === "skipped";
  const pct = fundedPct(goal.funding);
  const row = useCheer<HTMLSpanElement>(`goal-full-${goal.id}`, pct >= 100);

  return (
    <Panel as="li" className="flex flex-col gap-3">
      <button type="button" className="absolute inset-0 z-10 w-full rounded-card hover:bg-foreground/5" aria-label={`Edit goal ${goal.name}`} aria-haspopup="dialog" onClick={onEdit} />
      <div className="flex items-baseline justify-between gap-3">
        <h3 className="m-0 min-w-0 truncate text-card-title text-foreground">{goal.name}</h3>
        {goal.ready && <span className="shrink-0 text-label-sm text-foreground">Ready to buy</span>}
        {skipped && <span className="shrink-0 text-label-sm text-muted-foreground">Skipped this month</span>}
      </div>
      <p className="m-0 font-mono text-body-sm tabular-nums text-foreground">{goalLine(goal)}</p>
      <AwaitingLine f={goal.funding} />
      <span ref={row} className="block">
        <Bar id={`goal-${goal.id}`} pct={pct} accent={goal.ready ? "emerald" : goalAccent(goal.status, goal.funding)} />
      </span>
      <ForecastLine f={goal.funding} />
      {goal.refill_left_paise > 0 && !goal.back_on_track_by && <p className="text-body-sm">{inr(goal.refill_left_paise)} left to refill · No refill date yet</p>}
      {goal.back_on_track_by && (
        <p className="m-0 text-body-sm text-foreground">
          {inr(goal.refill_left_paise)} left to refill, estimated by {monthName(goal.back_on_track_by, today)}
        </p>
      )}
      {skipped && goal.skipped_paise > 0 && (
        <p className="m-0 text-body-sm text-muted-foreground">{inr(goal.skipped_paise)} {goal.bucket === "needs" ? "stays in savings" : "returns to your allowance"} this month.</p>
      )}
      {goal.fixes.map((f) => (
        <p key={f} className="m-0 text-body-sm text-muted-foreground">
          {f}
        </p>
      ))}
    </Panel>
  );
}

/** Goals put away: any can come back, with its history. */
function ArchivedGoals({ onEdit }: { onEdit: (g: ArchivedGoal) => void }) {
  const { data } = useArchivedGoals();
  if (!data || data.length === 0) return null;
  return (
    <section aria-labelledby="archived-h" className="flex flex-col gap-3">
      <SectionHead id="archived-h" title="Put away" note={`${data.length}`} />
      <Panel as="div">
        <BudgetList label="Put away" rows={data} className="m-0 flex list-none flex-col divide-y divide-separator p-0">
          {(g) => (
            <li key={g.goal_id}>
              <button type="button" aria-haspopup="dialog" className="flex min-h-11 w-full items-center justify-between gap-3 py-2.5 text-left" aria-label={`Put away goal ${g.name}`} onClick={() => onEdit(g)}>
              <span className="min-w-0">
                <span className="block truncate text-body-md text-foreground">{g.name}</span>
                <span className="block font-mono text-body-sm tabular-nums text-muted-foreground">
                  {inr(g.saved_paise)} of {inr(g.target_paise)} saved
                </span>
              </span>
              </button>
            </li>
          )}
        </BudgetList>
      </Panel>
    </section>
  );
}

/** 42 -> "4.2 months"; 10 -> "1 month". */
function coverWords(tenths: number | null): string {
  if (tenths == null) return "None yet";
  const n = tenths % 10 === 0 ? String(tenths / 10) : (tenths / 10).toFixed(1);
  return `${n} ${tenths === 10 ? "month" : "months"}`;
}

/** The tiles over the list: emergency cover and what is really saved. */
function Summary({ out }: { out: GoalsOut }) {
  const s = out.summary;
  return (
    <section aria-label="Goals summary" className="grid grid-cols-2 items-stretch gap-3">
      <Kpi label="Emergency cover" dot="blue" value={coverWords(s.months_covered_tenths)} note="of your essential costs" />
      <Kpi label="Saved" dot="emerald" value={inr(s.funded_paise)} note={`of ${inr(s.target_paise)} across ${s.active} ${s.active === 1 ? "goal" : "goals"}`} />
    </section>
  );
}

/** Which goal gets money first, for whoever asks; folded under the list. */
function FillOrder({ out }: { out: GoalsOut }) {
  const byId = new Map(out.goals.map((g) => [g.id, g]));
  const order = out.summary.fill_order.map((id) => byId.get(id)).filter((g): g is GoalOut => g !== undefined);
  if (order.length === 0) return null;
  return (
    <Panel as="div" className="py-2 md:py-3">
      <details className="group">
        <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between gap-3 [&::-webkit-details-marker]:hidden">
          <h3 id="fill-h" className="m-0 text-card-title text-foreground">
            Which goal fills first
          </h3>
          <ChevronDown aria-hidden size={16} className="transition-transform duration-180 ease-state group-open:rotate-180" />
        </summary>
        <p className="m-0 py-2 text-body-sm text-muted-foreground">
          Safety money fills from your savings first, the most important first. Saving up for something takes a little of your own spending money each month.
        </p>
        <ol aria-labelledby="fill-h" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
          {order.map((g, i) => (
            <li key={g.id} className="flex items-center gap-3 py-2">
              <span className="w-5 font-mono text-label-sm tabular-nums text-muted-foreground">{i + 1}</span>
              <span className="min-w-0 flex-1 truncate text-body-sm text-foreground">{g.name}</span>
              <span className="text-label-sm text-muted-foreground">{g.bucket === "needs" ? "Safety money" : "Saving up"}</span>
            </li>
          ))}
        </ol>
      </details>
    </Panel>
  );
}

export function GoalsSection() {
  const goals = useGoals();
  const plan = usePlan();
  // Today on this device, for the month words only when the plan has not loaded yet.
  const today = plan.data?.today ?? localDay();
  const [editing, setEditing] = useState<GoalOut | ArchivedGoal | "new" | null>(null);
  const done = () => setEditing(null);
  const list = goals.data?.goals ?? [];
  return (
    <div className="flex flex-col gap-6">
      <section id="goals" aria-labelledby="goals-h" className="flex scroll-mt-32 flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <SectionHead id="goals-h" title="Goals" note={list.length || undefined} />
          <Button onClick={() => setEditing("new")}>Add a goal</Button>
        </div>
        {goals.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {goals.error.message}
          </p>
        )}
        {goals.isPending && <CardsSkeleton label="Loading goals" />}
        {goals.data && list.length > 0 && <Summary out={goals.data} />}
        {goals.data && <FundingGaps recovery={goals.data.recovery} />}
        {goals.data && list.length === 0 && <p className="m-0 text-body-md text-muted-foreground">No goals yet.</p>}
        {list.length > 0 && (
          <BudgetList label="Goals" rows={list} className="m-0 grid list-none gap-3 p-0 md:grid-cols-2">
            {(g) => <GoalItem key={g.id} goal={g} today={today} onEdit={() => setEditing(g)} />}
          </BudgetList>
        )}
        {editing === "new" ? (
          <Sheet title="Add a goal" onClose={done}><GoalForm onDone={done} /></Sheet>
        ) : editing && <GoalSheet goal={editing} onDone={done} />}
        {goals.data && <FillOrder out={goals.data} />}
      </section>
      <ArchivedGoals onEdit={setEditing} />
    </div>
  );
}
