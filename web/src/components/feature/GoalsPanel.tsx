import { useEffect, useRef, useState } from "react";
import { Milestone } from "@/components/feature/Milestone";
import { Archive, Pencil, PiggyBank, ShoppingBag } from "lucide-react";

import type { Goal, GoalBucket, GoalInput } from "@/services/types";
import { ChipGroup } from "@/components/ui/chips";
import {
  useArchiveGoal,
  useBoughtGoal,
  useContribute,
  useGoals,
  useSaveGoal,
} from "@/hooks/usePlanner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Select } from "@/components/ui/select";
import { formatDay } from "@/utils/dates";
import { formatINR, paiseToInput, toPaise } from "@/utils/money";
import { cn } from "@/utils/cn";
import { Ring } from "@/components/ui/ring";
import {
  colorForId,
  partyColor,
  PARTY_HEX,
} from "@/utils/categoryColors";
import {
  GOAL_STATUS_LABEL,
  GOAL_STATUS_TONE,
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
    <section aria-labelledby="ready-h" className="space-y-2 rounded-2xl bg-good-tint p-4">
      <h3 id="ready-h" className="m-0 text-[15px] font-semibold text-good">
        Ready to buy
      </h3>
      <ul className="m-0 list-none space-y-3 p-0">
        {goals.map((g) => (
          <li key={g.id} className="flex flex-wrap items-center gap-3">
            <ShoppingBag className="h-[18px] w-[18px] shrink-0 text-good" strokeWidth={1.8} aria-hidden />
            <span className="min-w-0 flex-1 text-[15px]">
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
    };
    save.mutate(body, { onSuccess: onDone });
  };

  return (
    <form
      onSubmit={submit}
      className="form-grid border-t border-border pt-6"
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

function GoalItem({ goal }: { goal: Goal }) {
  const [mode, setMode] = useState<"none" | "contribute" | "edit">("none");
  const archive = useArchiveGoal();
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

  // Each goal keeps its own colour; a reached goal turns mint.
  const color = done ? "mint" : colorForId(goal.id);

  return (
    <li className="space-y-3 border-t border-border py-5 text-sm first:border-t-0 first:pt-1">
      <Milestone id={done ? `goal:${goal.id}:done` : null} reached={done} />
      <div className="flex items-start justify-between gap-4">
        <div aria-hidden className="shrink-0">
          <Ring value={pct} size={48} color={PARTY_HEX[color]} label={`${goal.name}: ${Math.round(pct)}% saved`} />
        </div>
        <div className="min-w-0 flex-1">
          <p className="truncate text-[15px] font-medium" title={goal.name}>
            {goal.name}
          </p>
          <p className="text-[13px] text-muted-foreground">
            {goal.bucket === "wants" ? "Want" : "Need"}
          </p>
          <p className="text-[13px] text-muted-foreground tabular-nums">
            {formatINR(goal.saved_paise)} of {formatINR(goal.target_paise)}
            {goal.target_date &&
              !done &&
              ` · by ${formatDay(goal.target_date)}`}
            {goal.target_date &&
              goal.months_left != null &&
              !done &&
              ` · ${goal.months_left} months left`}
            {done &&
              goal.reached_by &&
              ` · reached ${formatDay(goal.reached_by)}`}
          </p>
        </div>
        <span
          className={cn(
            "shrink-0 rounded-full px-2.5 py-1 text-xs font-semibold",
            GOAL_STATUS_TONE[goal.status],
          )}
        >
          {GOAL_STATUS_LABEL[goal.status]}
        </span>
      </div>

      <div
        role="progressbar"
        aria-label={`${goal.name} progress`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct}
        className="h-2.5 w-full overflow-hidden rounded-full"
        style={{ background: partyColor(color, 0.15) }}
      >
        <div
          className="h-full rounded-full transition-[width] duration-700"
          style={{
            width: `${pct}%`,
            background: `${partyColor(color)}`,
          }}
        />
      </div>

      <RewardChips
        rewards={forGoal(rewards?.rewards, goal.id)}
        goalName={goal.name}
      />

      {!done && goal.this_month_paise > 0 && (
        <p className="font-medium">
          This month: {formatINR(goal.this_month_paise)} from{" "}
          {goal.bucket === "wants" ? "spending" : "savings"}, with the move to your reserve
        </p>
      )}
      {goal.status === "waiting" && (
        <p className="text-muted-foreground">
          {goal.bucket === "wants"
            ? "Give it a date to start saving for it month by month."
            : "Starts once the needs above it are full."}
        </p>
      )}

      {goal.status === "behind" && goal.fixes.length > 0 && (
        <div className="rounded-md bg-warn-tint p-4 text-warn">
          <p className="mb-2 font-medium">To get back on track:</p>
          <ul className="list-disc space-y-1 pl-5">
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
        <GoalForm initial={goal} onDone={() => setMode("none")} />
      )}

      {mode === "none" && (
        <div className="flex flex-wrap gap-2">
          <Button
            size="sm"
            variant="outline"
            onClick={() => setMode("contribute")}
          >
            <PiggyBank className="mr-1.5 h-4 w-4" />I put money in
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => setMode("edit")}
            aria-label={`Edit ${goal.name}`}
          >
            <Pencil className="mr-1.5 h-4 w-4" />
            Edit
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={onArchive}
            disabled={archive.isPending}
            aria-label={`Archive ${goal.name}`}
          >
            <Archive className="mr-1.5 h-4 w-4" />
            Archive
          </Button>
        </div>
      )}
    </li>
  );
}

// ---------- the section ----------

/** Goals you put away. Restoring one brings its history back too. */
function ArchivedGoals() {
  const { data } = useArchivedGoals();
  const restore = useUnarchiveGoal();
  if (!data || data.length === 0) return null;
  return (
    <details className="rounded-2xl border border-border px-4 py-3 text-sm">
      <summary className="cursor-pointer font-medium">
        Archived goals ({data.length})
      </summary>
      <ul className="ledger mt-2">
        {data.map((g) => (
          <li key={g.goal_id} className="ledger-row">
            <span className="min-w-0">
              <span className="block truncate font-medium">{g.name}</span>
              <span className="block text-[13px] text-muted-foreground tabular-nums">
                {formatINR(g.saved_paise)} of {formatINR(g.target_paise)}
              </span>
            </span>
            <Button
              size="sm"
              variant="outline"
              disabled={restore.isPending}
              onClick={() => restore.mutate(g.goal_id)}
            >
              Restore
            </Button>
          </li>
        ))}
      </ul>
    </details>
  );
}

export function GoalsPanel() {
  const { data, isLoading, isError } = useGoals();
  const save = useSaveGoal();
  const [adding, setAdding] = useState(false);
  const covered = monthsCoveredLabel(data?.months_covered_tenths ?? null);

  return (
    <Card id="goals" className="scroll-mt-24">
      <CardHeader className="space-y-2 pb-4">
        <CardTitle className="text-[32px]">
          <span className="brand-text">Goals</span>
        </CardTitle>
        <p className="text-sm text-muted-foreground max-w-prose">
          Needs fill from your savings in priority order. Wants take a little of your spending
          money each month. Both go to your reserve in the one monthly move.
        </p>
        {covered && (
          <p className="pill pill-sky w-fit text-sm font-medium">
            Emergency cover: <span className="tabular-nums">{covered}</span>
          </p>
        )}
        {data?.reserve && data.reserve.goals_saved_paise > 0 && (
          <p className="text-sm text-muted-foreground max-w-prose" data-testid="reserve-holds">
            {data.reserve.account_name} holds{" "}
            <span className="tabular-nums">{formatINR(data.reserve.savings_paise)}</span> of savings
            for the{" "}
            <span className="tabular-nums">{formatINR(data.reserve.goals_saved_paise)}</span> your goals
            count as saved
            {data.reserve.short_paise > 0
              ? `: ${formatINR(data.reserve.short_paise)} short.`
              : ", all of it there."}
          </p>
        )}
      </CardHeader>
      <CardContent className="space-y-6">
        {isLoading && (
          <p className="text-sm text-muted-foreground">Loading goals...</p>
        )}
        {isError && (
          <p className="text-sm text-destructive">
            Could not load goals. Try again in a moment.
          </p>
        )}

        {data?.emergency_suggested_paise != null &&
          data.emergency_suggested_paise > 0 && (
            <div className="flex flex-col gap-3 rounded-2xl border border-grape/30 bg-grape/10 p-5 text-sm sm:flex-row sm:items-center sm:justify-between">
              <p className="font-medium">
                Start an emergency fund of{" "}
                {formatINR(data.emergency_suggested_paise)} (6 months of needs)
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
          <EmptyScene scene="sprout" title="No goals yet">
            Plant one: a trip, a wedding, a rainy-day fund.
          </EmptyScene>
        )}
        {data && data.goals.length > 0 && (
          <ul className="ledger">
            {data.goals.map((g) => (
              <GoalItem key={g.id} goal={g} />
            ))}
          </ul>
        )}

        {data && data.unallocated_paise > 0 && (
          <p className="rounded-md bg-muted p-4 text-sm">
            {formatINR(data.unallocated_paise)} of this month's savings not
            assigned yet.
          </p>
        )}


        <ArchivedGoals />

        {adding ? (
          <GoalForm onDone={() => setAdding(false)} />
        ) : (
          <div>
            <Button variant="outline" onClick={() => setAdding(true)}>
              Add a goal
            </Button>
          </div>
        )}
      </CardContent>
    </Card>
  );
}
