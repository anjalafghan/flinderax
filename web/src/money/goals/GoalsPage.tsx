import { useCheer } from "@/motion/useCheer";
import { CardsSkeleton } from "@/components/ui/skeleton";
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
import { ChevronDown } from "lucide-react";
import { fundedPct, goalAccent, fundedText } from "./funded";
import { GoalForm } from "./GoalForm";

/** "₹40,000 of ₹1,20,000 saved · ₹20,000 a month". */
function goalLine(g: GoalOut): string {
  return g.this_month_paise > 0 ? `${fundedText(g.funding)} · ${inr(g.this_month_paise)} a month` : fundedText(g.funding);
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

/** One goal: what is saved, when it will be ready, and one thing to do. The rest is behind More. */
function GoalItem({ goal, today }: { goal: GoalOut; today: string }) {
  const [more, setMore] = useState(false);
  const [mode, setMode] = useState<"none" | "contribute" | "edit">("none");
  const archive = useArchiveGoal();
  const unarchive = useUnarchiveGoal();
  const skip = useSkipGoal();
  const bought = useBoughtGoal();
  const skipped = goal.status === "skipped";
  const pct = fundedPct(goal.funding);
  const row = useCheer<HTMLSpanElement>(`goal-full-${goal.id}`, pct >= 100);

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
        <div className="flex flex-wrap gap-2">
          {goal.ready ? (
            <Button variant="solid" disabled={bought.isPending} onClick={() => bought.submit({ goal_id: goal.id })}>
              Bought it
            </Button>
          ) : (
            <Button aria-label={`Put money in ${goal.name}`} onClick={() => setMode("contribute")}>
              Put money in
            </Button>
          )}
          <Button variant="secondary" aria-label={`More for ${goal.name}`} aria-expanded={more} onClick={() => setMore(!more)}>
            More
            <ChevronDown aria-hidden size={16} className={more ? "rotate-180" : undefined} />
          </Button>
        </div>
      )}
      {mode === "none" && more && (
        <div className="surface-enter flex flex-wrap gap-2 border-t border-separator pt-3">
          {goal.protected && <p className="m-0 w-full text-body-sm text-muted-foreground">Kept safe: money only leaves it when you choose to take it out.</p>}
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
          <ChevronDown aria-hidden size={16} className="group-open:rotate-180" />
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
        {/* The page's own title above already says Goals. */}
        <h2 id="goals-h" className="sr-only">
          Your goals
        </h2>
        {goals.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {goals.error.message}
          </p>
        )}
        {goals.isPending && <CardsSkeleton label="Loading goals" />}
        {goals.data && list.length > 0 && <Summary out={goals.data} />}
        {goals.data && <FundingGaps recovery={goals.data.recovery} />}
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
        {goals.data && <FillOrder out={goals.data} />}
      </section>
      <ArchivedGoals />
    </div>
  );
}
