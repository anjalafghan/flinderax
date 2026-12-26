import { useState } from "react";

import { Button } from "@/components/ui/button";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Sheet } from "@/components/ui/sheet";
import { toast } from "@/components/ui/toast";
import { OtherActions } from "@/components/ui/unsaved";
import { useTyped } from "@/hooks/useTyped";
import type { ArchivedGoal, GoalOut } from "@/services/generated";
import { useArchiveGoal, useBoughtGoal, useContribute, useSkipGoal, useUnarchiveGoal } from "./api";
import { GoalForm } from "./GoalForm";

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
    <form aria-label={`Put money in ${goal.name}`} onSubmit={submit} noValidate className="flex flex-col gap-3">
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
      <Button type="submit" className="self-end" aria-label={`Put money in ${goal.name}`} disabled={contribute.isPending}>
        Put money in
      </Button>
    </form>
  );
}

export function GoalSheet({ goal, onDone }: { goal: GoalOut | ArchivedGoal; onDone: () => void }) {
  const archive = useArchiveGoal();
  const unarchive = useUnarchiveGoal();
  const skip = useSkipGoal();
  const put = useTyped();
  const details = useTyped();
  const say = (words: string) => () => {
    toast.success(words);
    onDone();
  };
  const bought = useBoughtGoal();
  const error = archive.error ?? skip.error ?? bought.error ?? unarchive.error;
  if ("goal_id" in goal) {
    return (
      <Sheet title={goal.name} onClose={onDone}>
        <Button aria-label={`Restore ${goal.name}`} disabled={unarchive.isPending} onClick={() => unarchive.submit({ goal_id: goal.goal_id }, say(`${goal.name} is back`))}>
          Restore
        </Button>
        {error && <p role="alert" className="text-body-sm text-accent-red">{error.message}</p>}
      </Sheet>
    );
  }
  const goal_id = goal.id;
  const skipped = goal.status === "skipped";
  const onArchive = () => archive.submit({ goal_id }, () => {
    toast(`${goal.name} put away`, { action: { label: "Undo", onClick: () => unarchive.submit({ goal_id }) } });
    onDone();
  });
  return (
    <Sheet title={goal.name} onClose={onDone}>
      {!goal.ready && (
        <fieldset disabled={details.typed} className="min-w-0 border-0 p-0" {...put.watch}>
          <ContributeForm goal={goal} onDone={say("Saved")} />
        </fieldset>
      )}
      <fieldset disabled={put.typed} className="flex min-w-0 flex-col gap-3 border-0 border-t border-solid border-separator p-0 pt-4" {...details.watch}>
        <h3 className="text-card-title">Goal details</h3>
        {goal.protected && <p className="m-0 text-body-sm text-muted-foreground">Money only leaves this goal when you choose to take it out.</p>}
        <GoalForm initial={goal} onDone={onDone} />
      </fieldset>
      <OtherActions waiting={put.typed || details.typed}>
        {error && <p role="alert" className="m-0 text-body-sm text-accent-red">{error.message}</p>}
        {goal.can_skip && (
          <Button variant="secondary" disabled={skip.isPending} onClick={() => skip.submit({ goal_id, skip: !skipped }, say(skipped ? "Back in this month" : "Skipped this month"))}>
            {skipped ? "Put in this month" : "Skip this month"}
          </Button>
        )}
        {(goal.ready || goal.repeat_months != null) && (
          <ConfirmButton disabled={bought.isPending} onConfirm={() => bought.submit({ goal_id }, say("Marked bought"))} confirmLabel="Confirm purchase">
            Bought it
          </ConfirmButton>
        )}
        <ConfirmButton disabled={archive.isPending} onConfirm={onArchive} confirmLabel="Tap again to archive">
          Archive<span className="sr-only"> {goal.name}</span>
        </ConfirmButton>
      </OtherActions>
    </Sheet>
  );
}
