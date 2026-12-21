import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Bar, Kpi, Panel, SectionHead } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import type { GoalOut, GoalsOut } from "@/services/generated";
import { localDay } from "@/utils/day";
import { usePlan } from "../api";
import { inr, monthName } from "../format";
import { useArchiveGoal, useArchivedGoals, useBoughtGoal, useContribute, useGoals, useSkipGoal, useUnarchiveGoal } from "./api";
import { AwaitingLine, ForecastLine, FundingGaps } from "./Funding";
import { fundedLine, fundedPct } from "./funded";
import { GoalForm } from "./GoalForm";

/**
 * "₹40,000 of ₹1,20,000 saved · ₹20,000 a month", or "₹417.16 funded of ₹1,00,000" when part of
 * it is promised elsewhere. When it is fully funded is the forecast's line. Every figure is the
 * server's.
 */
function goalLine(g: GoalOut, today: string): string {
  const parts = [fundedLine(g)];
  if (g.this_month_paise > 0) parts.push(`${inr(g.this_month_paise)} a month`);
  // Without a forecast (an older server), its ready month.
  if (!g.funding && !g.ready && g.ready_by) parts.push(`ready by ${monthName(g.ready_by, today)}`);
  return parts.join(" · ");
}

function ContributeForm({ goal, onDone }: { goal: GoalOut; onDone: () => void }) {
  const [amount, setAmount] = useState("");
  const [note, setNote] = useState("");
  const [error, setError] = useState<string | null>(null);
  const contribute = useContribute();
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!amount.trim()) return setError("Type an amount. A minus sign takes money out.");
    setError(null);
    contribute.submit({ goal_id: goal.id, amount: amount.trim(), ...(note.trim() ? { note: note.trim() } : {}) }, onDone);
  };
  return (
    <form onSubmit={submit} noValidate className="flex flex-col gap-3 border-t border-separator pt-3">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`contrib-${goal.id}`}>Amount put in</Label>
        <MoneyInput id={`contrib-${goal.id}`} value={amount} onChange={(e) => setAmount(e.target.value)} />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`contrib-note-${goal.id}`}>Note (optional)</Label>
        <Input id={`contrib-note-${goal.id}`} value={note} maxLength={200} onChange={(e) => setNote(e.target.value)} placeholder="e.g. Diwali bonus" />
      </div>
      {(error ?? contribute.error?.message) && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error ?? contribute.error?.message}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" disabled={contribute.isPending}>
          Save
        </Button>
      </div>
    </form>
  );
}

function GoalItem({ goal, today }: { goal: GoalOut; today: string }) {
  const [mode, setMode] = useState<"none" | "contribute" | "edit">("none");
  const archive = useArchiveGoal();
  const unarchive = useUnarchiveGoal();
  const skip = useSkipGoal();
  const bought = useBoughtGoal();
  const skipped = goal.status === "skipped";
  const pct = fundedPct(goal);

  const onArchive = () =>
    archive.submit({ goal_id: goal.id }, () =>
      toast(`${goal.name} put away`, { action: { label: "Undo", onClick: () => unarchive.submit({ goal_id: goal.id }) } }),
    );

  const error = archive.error ?? skip.error ?? bought.error;

  return (
    <Panel as="li" className="flex flex-col gap-3">
      <div className="flex items-baseline justify-between gap-3">
        <h3 className="m-0 min-w-0 truncate text-card-title text-foreground">{goal.name}</h3>
        {goal.ready && <span className="shrink-0 text-label-sm text-foreground">Ready to buy</span>}
        {skipped && <span className="shrink-0 text-label-sm text-muted-foreground">Skipped this month</span>}
      </div>
      <p className="m-0 font-mono text-body-sm tabular-nums text-foreground">{goalLine(goal, today)}</p>
      <AwaitingLine goal={goal} />
      <Bar pct={pct} accent={goal.ready ? "emerald" : "ink"} />
      <ForecastLine goal={goal} />
      {goal.protected && <p className="text-body-sm">Protected · explicit withdrawals only</p>}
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
      {error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error.message}
        </p>
      )}
      {mode === "contribute" && <ContributeForm goal={goal} onDone={() => setMode("none")} />}
      {mode === "edit" && (
        <div className="border-t border-separator pt-3">
          <GoalForm initial={goal} onDone={() => setMode("none")} />
        </div>
      )}
      {mode === "none" && (
        <div className="flex flex-wrap gap-2 border-t border-separator pt-3">
          {goal.ready ? (
            <Button variant="solid" disabled={bought.isPending} onClick={() => bought.submit({ goal_id: goal.id })}>
              Bought it
            </Button>
          ) : (
            <Button aria-label={`Put money in ${goal.name}`} onClick={() => setMode("contribute")}>
              Put money in
            </Button>
          )}
          <Button variant="secondary" aria-label={`Edit ${goal.name}`} onClick={() => setMode("edit")}>
            Edit
          </Button>
          {goal.can_skip && (
            <Button variant="secondary" disabled={skip.isPending} onClick={() => skip.submit({ goal_id: goal.id, skip: !skipped })}>
              {skipped ? "Put in this month" : "Skip this month"}
            </Button>
          )}
          {goal.repeat_months != null && !goal.ready && (
            <Button variant="secondary" disabled={bought.isPending} onClick={() => bought.submit({ goal_id: goal.id })}>
              Bought it
            </Button>
          )}
          <Button variant="secondary" aria-label={`Archive ${goal.name}`} disabled={archive.isPending} onClick={onArchive}>
            Archive
          </Button>
        </div>
      )}
    </Panel>
  );
}

/** Goals put away: any can come back, with its history. */
function ArchivedGoals() {
  const { data } = useArchivedGoals();
  const restore = useUnarchiveGoal();
  if (!data || data.length === 0) return null;
  return (
    <section aria-labelledby="archived-h" className="flex flex-col gap-3">
      <SectionHead id="archived-h" title="Put away" note={`${data.length}`} />
      <Panel as="div">
        <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
          {data.map((g) => (
            <li key={g.goal_id} className="flex items-center justify-between gap-3 py-2.5">
              <span className="min-w-0">
                <span className="block truncate text-body-md text-foreground">{g.name}</span>
                <span className="block font-mono text-body-sm tabular-nums text-muted-foreground">
                  {inr(g.saved_paise)} of {inr(g.target_paise)} saved
                </span>
              </span>
              <Button variant="secondary" aria-label={`Restore ${g.name}`} disabled={restore.isPending} onClick={() => restore.submit({ goal_id: g.goal_id })}>
                Restore
              </Button>
            </li>
          ))}
        </ul>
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

/** The tiles over the list (the old Goals panel): emergency cover, what counts as saved, and the order goals fill in. */
function Summary({ out }: { out: GoalsOut }) {
  const s = out.summary;
  const byId = new Map(out.goals.map((g) => [g.id, g]));
  const order = s.fill_order.map((id) => byId.get(id)).filter((g): g is GoalOut => g !== undefined);
  return (
    <>
      <section aria-label="Goals summary" className="grid grid-cols-2 items-stretch gap-3">
        <Kpi label="Emergency cover" dot="blue" value={coverWords(s.months_covered_tenths)} note="Accessible emergency money divided by monthly essentials. Review costs in Financial review." />
        <Kpi
          label="Funded"
          dot="emerald"
          value={inr(s.funded_paise)}
          note={
            s.funded_paise < s.saved_paise
              ? `${inr(s.saved_paise)} allocated · ${inr(s.saved_paise - s.funded_paise)} awaiting funding`
              : `of ${inr(s.target_paise)} across ${s.active} ${s.active === 1 ? "goal" : "goals"}`
          }
        />
      </section>
      {order.length > 0 && (
        <Panel as="div" className="flex flex-col gap-3">
          <SectionHead as="h3" id="fill-h" title="How goals fill" />
          <p className="m-0 text-body-sm text-muted-foreground">
            Safety money fills from your savings first, the most important first. Saving up for something takes a little of your own spending money each month. Skipped safety contributions stay in savings. Only an explicitly chosen withdrawal can draw on protected goals.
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
        </Panel>
      )}
    </>
  );
}

/** Money › Goals (`/money/goals`, S5-R12): every goal with its line, and the editor (borrow B2). */
export default function GoalsPage() {
  const goals = useGoals();
  const plan = usePlan();
  // Today on this device, for the month words only when the plan has not loaded yet.
  const today = plan.data?.today ?? localDay();
  const [adding, setAdding] = useState(false);
  const list = goals.data?.goals ?? [];
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
      <section aria-labelledby="goals-h" className="flex flex-col gap-3">
        <SectionHead id="goals-h" title="Goals" note={goals.data ? `${list.length}` : undefined} />
        {goals.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {goals.error.message}
          </p>
        )}
        {goals.data && list.length > 0 && <Summary out={goals.data} />}
        {goals.data && <FundingGaps recovery={goals.data.recovery} accounts={goals.data.accounts} />}
        {goals.data && list.length === 0 && !adding && <p className="m-0 text-body-md text-muted-foreground">No goals yet.</p>}
        {list.length > 0 && (
          <ul className="m-0 flex list-none flex-col gap-3 p-0">
            {list.map((g) => (
              <GoalItem key={g.id} goal={g} today={today} />
            ))}
          </ul>
        )}
        {adding ? (
          <Panel>
            <GoalForm onDone={() => setAdding(false)} />
          </Panel>
        ) : (
          <Button className="self-start" onClick={() => setAdding(true)}>
            Add a goal
          </Button>
        )}
      </section>
      <ArchivedGoals />
    </div>
  );
}
