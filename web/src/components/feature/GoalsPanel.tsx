import { useEffect, useRef, useState } from "react";
import { Archive, ChevronDown, Pencil, PiggyBank, ShoppingBag, SkipForward, Undo2 } from "lucide-react";

import type { Goal, GoalBucket, GoalHold, GoalInput } from "@/services/types";
import { ChipGroup } from "@/components/ui/chips";
import {
  useArchiveGoal,
  useBoughtGoal,
  useContribute,
  useGoals,
  useSaveGoal,
  useSkipGoal,
} from "@/hooks/usePlanner";
import { Button } from "@/components/ui/button";
import { Bar, Kpi, Panel, SectionHead, pillClass, type Accent } from "@/components/ui/panel";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Select } from "@/components/ui/select";
import { formatDay } from "@/utils/dates";
import { formatINR, paiseToInput, toPaise } from "@/utils/money";
import { cn } from "@/utils/cn";
import {
  GOAL_STATUS_LABEL,
  monthsCoveredLabel,
  progressPercent,
} from "@/utils/planner";
import { useArchivedGoals, useUnarchiveGoal } from "@/hooks/usePlanner";
import { EmptyScene } from "@/components/ui/EmptyScene";
import { success } from "@/utils/motion";
import { RewardChips } from "@/components/feature/RewardChips";
import { useRewards } from "@/services/rewards";
import { forGoal } from "@/utils/rewards";

// ---------- ready to buy ----------

/** Goals saved up in full: the money is in the reserve, so take it out and buy the thing. */
function ReadyToBuy({ goals, reserve }: { goals: Goal[]; reserve: string }) {
  const bought = useBoughtGoal();
  if (goals.length === 0) return null;
  return (
    <section aria-labelledby="ready-h" className="space-y-2 rounded-card border border-accent-emerald/35 bg-accent-emerald/10 p-5">
      <h3 id="ready-h" className="m-0 text-label-md text-accent-emerald">
        Ready to buy
      </h3>
      <ul className="m-0 list-none space-y-3 p-0">
        {goals.map((g) => (
          <li key={g.id} className="flex flex-wrap items-center gap-3">
            <ShoppingBag className="h-[18px] w-[18px] shrink-0 text-accent-emerald" strokeWidth={1.8} aria-hidden />
            <span className="min-w-0 flex-1 text-body-md">
              <span className="font-medium">{g.name}</span>: take {formatINR(g.target_paise)} out of {reserve} and buy it.
            </span>
            <Button size="sm" disabled={bought.isPending} onClick={() => bought.mutate(g.id)}>
              Bought
            </Button>
          </li>
        ))}
      </ul>
    </section>
  );
}

// ---------- add / edit form ----------

interface GoalFormProps {
  initial?: Goal;
  onDone: () => void;
}

function GoalForm({ initial, onDone }: GoalFormProps) {
  const [name, setName] = useState(initial?.name ?? "");
  const [target, setTarget] = useState(
    initial ? paiseToInput(initial.target_paise) : "",
  );
  const [date, setDate] = useState(initial?.target_date ?? "");
  const [priority, setPriority] = useState(String(initial?.priority ?? 3));
  const emergency = initial?.kind === "emergency";
  const [bucket, setBucket] = useState<GoalBucket>(initial?.bucket ?? "needs");
  const [repeat, setRepeat] = useState(String(initial?.repeat_months ?? ""));
  const [hold, setHold] = useState<GoalHold>(initial?.hold ?? "move");
  const [error, setError] = useState<string | null>(null);
  const save = useSaveGoal();

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const amount = toPaise(target);
    if (!name.trim() || amount === null || amount <= 0) {
      return setError("Add a name and a target above zero.");
    }
    if (bucket === "wants" && !date) {
      return setError("Say when you want it: a want is saved for month by month until then.");
    }
    if (repeat && !date) {
      return setError("Say when it is next due: a goal that comes round again needs a date.");
    }
    setError(null);
    const body: GoalInput = {
      goal_id: initial?.id,
      name: name.trim(),
      kind: initial?.kind ?? "custom",
      target_paise: amount,
      target_date: date || null,
      priority: Number(priority),
      account_id: initial?.account_id ?? null,
      bucket,
      repeat_months: repeat ? Number(repeat) : null,
      hold,
    };
    save.mutate(body, { onSuccess: onDone });
  };

  return (
    <form
      onSubmit={submit}
      className="form-grid"
      noValidate
    >
      <div className="field col-span-full">
        <Label htmlFor={`goal-name-${initial?.id ?? "new"}`}>Name</Label>
        <Input
          id={`goal-name-${initial?.id ?? "new"}`}
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="e.g. New laptop"
        />
      </div>
      <div className="field">
        <Label htmlFor={`goal-target-${initial?.id ?? "new"}`}>Target</Label>
        <MoneyInput
          id={`goal-target-${initial?.id ?? "new"}`}
          value={target}
          onChange={(e) => setTarget(e.target.value)}
        />
      </div>
      {!emergency && (
        <div className="field col-span-full">
          <Label id={`goal-bucket-${initial?.id ?? "new"}`}>Is it a need or a want?</Label>
          <ChipGroup
            label="Is it a need or a want?"
            value={bucket}
            onChange={setBucket}
            options={[
              { value: "needs", label: "Need: from savings" },
              { value: "wants", label: "Want: from spending" },
            ]}
          />
          <p className="m-0 text-[13px] text-muted-foreground">
            {bucket === "needs"
              ? "Filled from your savings in priority order, before the next need gets anything."
              : "Saved a little each month until its date, out of your spending money."}
          </p>
        </div>
      )}
      <div className="field">
        <Label htmlFor={`goal-date-${initial?.id ?? "new"}`}>
          {bucket === "wants" ? "By" : "By (optional)"}
        </Label>
        <Input
          id={`goal-date-${initial?.id ?? "new"}`}
          type="date"
          value={date}
          onChange={(e) => setDate(e.target.value)}
        />
      </div>
      <div className="field">
        <Label htmlFor={`goal-priority-${initial?.id ?? "new"}`}>
          Priority
        </Label>
        <Select
          id={`goal-priority-${initial?.id ?? "new"}`}
          value={priority}
          onChange={(e) => setPriority(e.target.value)}
        >
          {[1, 2, 3, 4, 5].map((p) => (
            <option key={p} value={p}>
              {p} {p === 1 ? "(first)" : p === 5 ? "(last)" : ""}
            </option>
          ))}
        </Select>
      </div>
      {!emergency && (
        <div className="field">
          <Label htmlFor={`goal-repeat-${initial?.id ?? "new"}`}>Comes round again</Label>
          <Select
            id={`goal-repeat-${initial?.id ?? "new"}`}
            value={repeat}
            onChange={(e) => setRepeat(e.target.value)}
          >
            <option value="">No, once</option>
            {[1, 2, 3, 4, 5, 6, 12, 24].map((m) => (
              <option key={m} value={m}>
                {m === 1 ? "Every month" : m === 12 ? "Every year" : m === 24 ? "Every two years" : `Every ${m} months`}
              </option>
            ))}
          </Select>
        </div>
      )}
      <div className="field col-span-full">
        <Label id={`goal-hold-${initial?.id ?? "new"}`}>Where its money waits</Label>
        <ChipGroup
          label="Where its money waits"
          value={hold}
          onChange={setHold}
          options={[
            { value: "move", label: "Move to the reserve" },
            { value: "keep", label: "Keep in the spending account" },
          ]}
        />
        <p className="m-0 text-[13px] text-muted-foreground">
          {hold === "move"
            ? "This month's share goes with the payday move to your reserve."
            : "This month's share stays in your spending account, set aside. Move it yourself if you like."}
        </p>
      </div>
      {error && (
        <p role="alert" className="col-span-full text-sm text-destructive">
          {error}
        </p>
      )}
      <div className="form-actions">
        <Button type="button" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" disabled={save.isPending}>
          {initial ? "Save goal" : "Add goal"}
        </Button>
      </div>
    </form>
  );
}

// ---------- one goal ----------

function ContributeForm({ goal, onDone }: { goal: Goal; onDone: () => void }) {
  const [amount, setAmount] = useState("");
  const [error, setError] = useState<string | null>(null);
  const contribute = useContribute();
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const paise = toPaise(amount);
    if (paise === null || paise === 0)
      return setError("Type an amount. Use a minus sign to take money out.");
    setError(null);
    contribute.mutate(
      { goal_id: goal.id, amount_paise: paise },
      { onSuccess: onDone },
    );
  };
  return (
    <form
      onSubmit={submit}
      className="flex flex-wrap items-end gap-3"
      noValidate
    >
      <div className="field min-w-0 flex-1">
        <Label htmlFor={`contrib-${goal.id}`}>Amount put in</Label>
        <MoneyInput
          id={`contrib-${goal.id}`}
          value={amount}
          onChange={(e) => setAmount(e.target.value)}
        />
      </div>
      <div className="flex gap-2">
        <Button type="button" size="sm" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" size="sm" disabled={contribute.isPending}>
          Save
        </Button>
      </div>
      {error && (
        <p role="alert" className="w-full text-sm text-destructive">
          {error}
        </p>
      )}
    </form>
  );
}

/** A goal's status as an accent: done emerald, on track blue, behind amber, the rest quiet. */
const STATUS_ACCENT: Record<Goal["status"], { badge: string; text: string; bar: Accent }> = {
  done: { badge: "border-accent-emerald/35 bg-accent-emerald/15 text-accent-emerald", text: "text-accent-emerald", bar: "emerald" },
  on_track: { badge: "border-accent-blue/35 bg-accent-blue/15 text-accent-blue", text: "text-accent-blue", bar: "blue" },
  open: { badge: "border-accent-blue/35 bg-accent-blue/15 text-accent-blue", text: "text-accent-blue", bar: "blue" },
  behind: { badge: "border-accent-amber/35 bg-accent-amber/15 text-accent-amber", text: "text-accent-amber", bar: "amber" },
  waiting: { badge: "border-separator bg-canvas text-muted-foreground", text: "text-muted-foreground", bar: "muted" },
  skipped: { badge: "border-separator bg-canvas text-muted-foreground", text: "text-muted-foreground", bar: "muted" },
};

const quietButton =
  "inline-flex min-h-8 items-center gap-1.5 rounded-input border border-separator bg-canvas px-3 text-body-sm text-muted-foreground transition-colors duration-180 ease-state hover:text-foreground disabled:opacity-60";

function GoalItem({ goal, rank }: { goal: Goal; rank: number }) {
  const [mode, setMode] = useState<"none" | "contribute" | "edit">("none");
  const archive = useArchiveGoal();
  const skip = useSkipGoal();
  const bought = useBoughtGoal();
  const skipped = goal.status === "skipped";
  const pct = progressPercent(goal.saved_paise, goal.target_paise);
  const { data: rewards } = useRewards();
  const done = goal.status === "done";
  // A goal that becomes done while you watch gets a little buzz; one that was already done stays quiet.
  const wasDone = useRef(done);
  useEffect(() => {
    if (done && !wasDone.current) success();
    wasDone.current = done;
  }, [done]);

  const onArchive = () => {
    if (window.confirm(`Archive "${goal.name}"? It will leave this list.`))
      archive.mutate(goal.id);
  };

  const tone = STATUS_ACCENT[goal.status];
  const when = [
    goal.target_date && !done ? `By ${formatDay(goal.target_date)}` : null,
    goal.target_date && goal.months_left != null && !done
      ? `${goal.months_left} ${goal.months_left === 1 ? "month" : "months"} left`
      : null,
    done && goal.reached_by ? `Reached ${formatDay(goal.reached_by)}` : null,
  ].filter(Boolean);

  return (
    <Panel as="li" className="flex flex-col gap-4">
      <div className="flex items-start justify-between gap-4">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-input border border-separator bg-canvas font-mono text-body-sm tabular-nums text-foreground">
            #{rank}
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="m-0 truncate text-card-title text-foreground" title={goal.name}>
                {goal.name}
              </h3>
              <span className="rounded-sm border border-separator bg-canvas px-2 py-0.5 text-body-sm text-muted-foreground">
                {goal.bucket === "wants" ? "Want" : "Need"}
              </span>
            </div>
            {when.length > 0 && (
              <p className="m-0 mt-0.5 text-body-sm tabular-nums text-muted-foreground">{when.join(" · ")}</p>
            )}
          </div>
        </div>
        <span className={cn("shrink-0 rounded-sm border px-2.5 py-1 text-body-sm font-medium", tone.badge)}>
          {GOAL_STATUS_LABEL[goal.status]}
        </span>
      </div>

      <div className="flex flex-col gap-2">
        <div className="flex items-baseline justify-between gap-2">
          <p className="m-0 font-metric text-section-title tabular-nums text-foreground">
            {formatINR(goal.saved_paise)}{" "}
            <span className="font-sans text-body-sm font-normal text-muted-foreground">
              of {formatINR(goal.target_paise)}
            </span>
          </p>
          <span className={cn("font-mono text-body-sm tabular-nums", pct > 0 ? tone.text : "text-muted-foreground")}>
            {pct}%
          </span>
        </div>
        <div
          role="progressbar"
          aria-label={`${goal.name} progress`}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={pct}
        >
          <Bar pct={pct} accent={tone.bar} track="bg-canvas" className="h-2" />
        </div>
        {!done && goal.this_month_paise > 0 && (
          <p className="m-0 text-body-sm text-foreground">
            This month: <span className="font-metric tabular-nums">{formatINR(goal.this_month_paise)}</span> from{" "}
            {goal.bucket === "wants" ? "spending" : "savings"},{" "}
            {goal.hold === "keep" ? "kept in your spending account" : "with the move to your reserve"}
          </p>
        )}
        {skipped && (
          <p className="m-0 text-body-sm text-foreground">
            Skipped this month: {formatINR(goal.skipped_paise ?? 0)} is yours to spend, and its date moved a month later.
          </p>
        )}
        {goal.status === "waiting" && (
          <p className="m-0 text-body-sm text-muted-foreground">
            {goal.bucket === "wants"
              ? "Give it a date to start saving for it month by month."
              : "Starts once the needs above it are full."}
          </p>
        )}
      </div>

      <RewardChips
        rewards={forGoal(rewards?.rewards, goal.id)}
        goalName={goal.name}
      />

      {goal.status === "behind" && goal.fixes.length > 0 && (
        <div className="flex flex-col gap-1.5 rounded-input border border-accent-amber/25 bg-accent-amber/10 px-4 py-3">
          <p className="m-0 text-label-sm text-accent-amber">To get back on track</p>
          <ul className="m-0 flex list-inside list-disc flex-col gap-1 p-0 text-body-sm text-foreground">
            {goal.fixes.map((f) => (
              <li key={f}>{f}</li>
            ))}
          </ul>
        </div>
      )}

      {mode === "contribute" && (
        <ContributeForm goal={goal} onDone={() => setMode("none")} />
      )}
      {mode === "edit" && (
        <div className="border-t border-separator pt-5">
          <GoalForm initial={goal} onDone={() => setMode("none")} />
        </div>
      )}

      {mode === "none" && (
        <div className="flex flex-wrap items-center gap-2 border-t border-separator pt-3">
          <button
            type="button"
            onClick={() => setMode("contribute")}
            className="inline-flex min-h-8 items-center gap-1.5 rounded-input border border-separator bg-raised px-3.5 text-body-sm text-foreground transition-colors duration-180 ease-state hover:border-muted-foreground"
          >
            <PiggyBank className="h-[15px] w-[15px]" aria-hidden />I put money in
          </button>
          <button
            type="button"
            onClick={() => setMode("edit")}
            aria-label={`Edit ${goal.name}`}
            className={quietButton}
          >
            <Pencil className="h-[15px] w-[15px]" aria-hidden />
            Edit
          </button>
          {goal.can_skip && (
            <button
              type="button"
              disabled={skip.isPending}
              onClick={() => skip.mutate({ goal_id: goal.id, skip: !skipped })}
              aria-label={skipped ? `Put ${goal.name} back in this month` : `Skip ${goal.name} this month`}
              className={quietButton}
            >
              {skipped ? <Undo2 className="h-[15px] w-[15px]" aria-hidden /> : <SkipForward className="h-[15px] w-[15px]" aria-hidden />}
              {skipped ? "Put in this month" : "Skip this month"}
            </button>
          )}
          {goal.repeat_months != null && !goal.ready && (
            <button
              type="button"
              disabled={bought.isPending}
              onClick={() => {
                if (window.confirm(`Bought ${goal.name}? What it saved is spent and the next one starts.`)) bought.mutate(goal.id);
              }}
              className={quietButton}
            >
              <ShoppingBag className="h-[15px] w-[15px]" aria-hidden />
              Bought it
            </button>
          )}
          <button
            type="button"
            onClick={onArchive}
            disabled={archive.isPending}
            aria-label={`Archive ${goal.name}`}
            className={quietButton}
          >
            <Archive className="h-[15px] w-[15px]" aria-hidden />
            Archive
          </button>
        </div>
      )}
    </Panel>
  );
}

// ---------- the section ----------

/** Goals you put away. Restoring one brings its history back too. */
function ArchivedGoals() {
  const { data } = useArchivedGoals();
  const restore = useUnarchiveGoal();
  if (!data || data.length === 0) return null;
  return (
    <details className="group overflow-hidden rounded-card border border-separator bg-card">
      <summary className="flex cursor-pointer list-none items-center justify-between px-5 py-4 text-label-md text-foreground transition-colors duration-180 ease-state hover:bg-raised/50">
        <span>
          Archived goals <span className="ml-1 font-mono text-muted-foreground">({data.length})</span>
        </span>
        <ChevronDown className="h-[18px] w-[18px] text-muted-foreground transition-transform group-open:rotate-180" aria-hidden />
      </summary>
      <ul className="m-0 list-none divide-y divide-separator border-t border-separator p-0">
        {data.map((g) => (
          <li key={g.goal_id} className="flex items-center justify-between gap-3 px-5 py-3">
            <span className="min-w-0">
              <span className="block truncate text-body-sm font-medium text-foreground">{g.name}</span>
              <span className="block text-body-sm tabular-nums text-muted-foreground">
                {formatINR(g.saved_paise)} of {formatINR(g.target_paise)}
              </span>
            </span>
            <button
              type="button"
              disabled={restore.isPending}
              onClick={() => restore.mutate(g.goal_id)}
              className="rounded-sm border border-separator bg-canvas px-2.5 py-1 text-body-sm text-muted-foreground transition-colors duration-180 ease-state hover:text-foreground disabled:opacity-60"
            >
              Restore
            </button>
          </li>
        ))}
      </ul>
    </details>
  );
}

/** Budget › Goals. `adding` can be driven from the page header ("Add a goal"); alone, it keeps its own. */
export function GoalsPanel({
  adding: addingProp,
  onAdding,
}: {
  adding?: boolean;
  onAdding?: (adding: boolean) => void;
} = {}) {
  const { data, isLoading, isError } = useGoals();
  const save = useSaveGoal();
  const [addingOwn, setAddingOwn] = useState(false);
  const adding = addingProp ?? addingOwn;
  const setAdding = onAdding ?? setAddingOwn;
  const covered = monthsCoveredLabel(data?.months_covered_tenths ?? null);
  const active = data?.goals ?? [];
  const savedTotal = active.reduce((a, g) => a + g.saved_paise, 0);
  const targetTotal = active.reduce((a, g) => a + g.target_paise, 0);
  const reserve = data?.reserve ?? null;

  return (
    <div id="goals" className="flex scroll-mt-24 flex-col gap-4 md:gap-6">
      {data && (
        <section aria-label="Goals summary" className="grid grid-cols-2 items-stretch gap-3 md:grid-cols-3 md:gap-4">
          <Kpi
            label="Emergency cover"
            dot="blue"
            value={covered ?? "None yet"}
            note="Needs fill first in priority order"
          />
          <Kpi
            label="Counted as saved"
            dot="emerald"
            value={formatINR(savedTotal)}
            note={`of ${formatINR(targetTotal)} across ${active.length} active ${active.length === 1 ? "goal" : "goals"}`}
          />
          {reserve && (
            <Kpi
              className="max-md:col-span-2"
              label={`${reserve.account_name} reserve`}
              dot={reserve.short_paise > 0 ? "amber" : "muted"}
              value={formatINR(reserve.savings_paise)}
              note={
                reserve.goals_saved_paise > 0 ? (
                  <span data-testid="reserve-holds">
                    {reserve.account_name} holds{" "}
                    <span className="tabular-nums">{formatINR(reserve.savings_paise)}</span> of savings for the{" "}
                    <span className="tabular-nums">{formatINR(reserve.goals_saved_paise)}</span> your goals count as
                    saved
                    {reserve.short_paise > 0 ? `: ${formatINR(reserve.short_paise)} short.` : ", all of it there."}
                  </span>
                ) : (
                  "Where the goals' money is kept"
                )
              }
            />
          )}
        </section>
      )}

      <div className="grid grid-cols-1 items-start gap-4 md:gap-6 lg:grid-cols-12">
        <section aria-label="Active goals" className="flex flex-col gap-3 md:gap-4 lg:col-span-8">
          {isLoading && <p className="m-0 text-body-sm text-muted-foreground">Loading goals...</p>}
          {isError && (
            <p className="m-0 text-body-sm text-destructive">Could not load goals. Try again in a moment.</p>
          )}

          {adding && (
            <Panel aria-label="Add a goal" className="flex flex-col gap-4">
              <SectionHead as="h3" title="Add a goal" />
              <GoalForm onDone={() => setAdding(false)} />
            </Panel>
          )}

          {data?.emergency_suggested_paise != null && data.emergency_suggested_paise > 0 && (
            <div className="flex flex-col gap-3 rounded-card border border-accent-blue/35 bg-accent-blue/10 p-5 text-body-md sm:flex-row sm:items-center sm:justify-between">
              <p className="m-0 font-medium">
                Start an emergency fund of {formatINR(data.emergency_suggested_paise)} (6 months of needs)
              </p>
              <Button
                size="sm"
                className="shrink-0 self-start sm:self-auto"
                disabled={save.isPending}
                onClick={() =>
                  save.mutate({
                    name: "Emergency fund",
                    kind: "emergency",
                    target_paise: data.emergency_suggested_paise!,
                    priority: 1,
                    target_date: null,
                    account_id: null,
                  })
                }
              >
                Start it
              </Button>
            </div>
          )}

          {data && (
            <ReadyToBuy goals={data.goals.filter((g) => g.ready)} reserve={data.reserve?.account_name ?? "your reserve"} />
          )}

          {data && data.goals.length === 0 && (
            <Panel>
              <EmptyScene scene="sprout" title="No goals yet">
                Plant one: a trip, a wedding, a rainy-day fund.
              </EmptyScene>
            </Panel>
          )}
          {data && data.goals.length > 0 && (
            <ul className="m-0 flex list-none flex-col gap-3 p-0 md:gap-4">
              {data.goals.map((g, i) => (
                <GoalItem key={g.id} goal={g} rank={i + 1} />
              ))}
            </ul>
          )}

          {data && data.unallocated_paise > 0 && (
            <p className="m-0 rounded-input border border-separator bg-card p-4 text-body-sm text-muted-foreground">
              {formatINR(data.unallocated_paise)} of this month's savings not assigned yet.
            </p>
          )}

          {!adding && !onAdding && (
            <div>
              <button type="button" className={pillClass} onClick={() => setAdding(true)}>
                Add a goal
              </button>
            </div>
          )}
        </section>

        <aside aria-label="Goal funding order and archive" className="flex flex-col gap-4 md:gap-5 lg:col-span-4">
          <Panel as="div" className="flex flex-col gap-4 md:p-5">
            <div>
              <h3 className="m-0 text-section-title text-foreground">How goals fill</h3>
              <p className="m-0 mt-1.5 text-body-sm leading-relaxed text-muted-foreground">
                Needs fill from your savings in priority order. Wants take a little of your spending money each month.
                Both go to your reserve in the one monthly move, unless a goal is kept in your spending account. Skip one
                for a month and its share is yours to spend.
              </p>
            </div>
            {active.length > 0 && (
              <ol className="m-0 list-none divide-y divide-separator overflow-hidden rounded-input border border-separator bg-canvas p-0">
                {active.map((g, i) => (
                  <li key={g.id} className="flex items-center justify-between gap-2 px-3.5 py-2.5">
                    <span className="min-w-0 truncate text-body-sm text-foreground">
                      <span className="mr-2 font-mono text-muted-foreground">{i + 1}.</span>
                      {g.name}
                    </span>
                    <span
                      className={cn(
                        "shrink-0 font-metric text-body-sm tabular-nums",
                        g.this_month_paise > 0 ? STATUS_ACCENT[g.status].text : "text-muted-foreground",
                      )}
                    >
                      {formatINR(g.this_month_paise)}/mo
                    </span>
                  </li>
                ))}
              </ol>
            )}
          </Panel>
          <ArchivedGoals />
        </aside>
      </div>
    </div>
  );
}
