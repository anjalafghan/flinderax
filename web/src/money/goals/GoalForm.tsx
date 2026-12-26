import { useState } from "react";

import { Button } from "@/components/ui/button";
import { ChipGroup } from "@/components/ui/chips";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import type { GoalBucket, GoalOut } from "@/services/generated";
import { paiseToInput } from "@/utils/money";
import { useAccounts } from "../api";
import { SaveAnyway } from "../SaveAnyway";
import { useCreateGoal, useGoals, useUpdateGoal, type GoalBody } from "./api";

/** The two kinds of goal, in the owner's words (the server's `wants` and `needs`). */
const BUCKETS: { value: GoalBucket; label: string }[] = [
  { value: "wants", label: "Saving up for something" },
  { value: "needs", label: "Safety money" },
];

const BUCKET_NOTE: Record<GoalBucket, string> = {
  wants: "Put by a little each month until its date, out of your own spending money.",
  needs: "Filled from your savings, the most important first.",
};

/** Pills at least 44px tall on a phone, in their own case. */
const CHIPS = "[&>button]:min-h-11 [&>button]:normal-case";

const REPEATS = [1, 2, 3, 4, 5, 6, 12, 24];
const repeatLabel = (m: number) => (m === 1 ? "Every month" : m === 12 ? "Every year" : m === 24 ? "Every two years" : `Every ${m} months`);

/**
 * Add or edit a goal (old `GoalsPanel.tsx` GoalForm, without the couple and wedding branches). The
 * target is sent as typed; the server reads the rupees, checks the rest again, and its refusal is
 * shown as it is.
 */
export function GoalForm({ initial, onDone }: { initial?: GoalOut; onDone: () => void }) {
  const id = initial?.id ?? "new";
  const [name, setName] = useState(initial?.name ?? "");
  const [target, setTarget] = useState(initial ? paiseToInput(initial.target_paise) : "");
  const [date, setDate] = useState(initial?.target_date?.slice(0, 10) ?? "");
  const [priority, setPriority] = useState(String(initial?.priority ?? 1));
  const [bucket, setBucket] = useState<GoalBucket>(initial?.bucket ?? "wants");
  const [repeat, setRepeat] = useState(initial?.repeat_months == null ? "" : String(initial.repeat_months));
  const [hold, setHold] = useState<"move" | "keep">(initial?.hold === "keep" ? "keep" : "move");
  const [safetyNet, setSafetyNet] = useState(initial?.safety_net ?? false);
  const [accountId, setAccountId] = useState(initial?.account_id ?? "");
  const [isEmergency, setIsEmergency] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { data: accounts } = useAccounts();
  const { data: goals } = useGoals();
  const hasEmergency = (goals?.goals ?? []).some((g) => g.kind === "emergency");
  const create = useCreateGoal();
  const update = useUpdateGoal();
  const save = initial ? update : create;
  const emergency = initial?.kind === "emergency";

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || !target.trim()) return setError("Add a name and a target above ₹0.");
    if (bucket === "wants" && !date) return setError("Say when you'd like it: it is put by month by month until then.");
    if (repeat && !date) return setError("Say when it is next due: a goal that comes round again needs a date.");
    setError(null);
    const body: GoalBody = {
      name: name.trim(),
      target: target.trim(),
      target_date: date || null,
      bucket,
      priority: Number(priority),
      repeat_months: repeat ? Number(repeat) : null,
      hold,
      ...(bucket === "needs" ? { safety_net: safetyNet } : {}),
    };
    if (accountId) body.account_id = accountId;
    if (initial) Object.assign(body, { goal_id: initial.id, kind: initial.kind });
    else if (bucket === "needs" && isEmergency) body.kind = "emergency";
    save.submit(body, () => {
      toast.success(initial ? "Saved" : "Added");
      onDone();
    });
  };

  return (
    <form onSubmit={submit} noValidate aria-label={initial ? `Edit ${initial.name}` : "New goal"} className="flex flex-col gap-4">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`goal-name-${id}`}>Name</Label>
        <Input id={`goal-name-${id}`} value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. New laptop" />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`goal-target-${id}`}>Target</Label>
        <MoneyInput id={`goal-target-${id}`} value={target} onChange={(e) => setTarget(e.target.value)} />
      </div>
      {!emergency && (
        <div className="flex flex-col gap-1.5">
          <Label id={`goal-bucket-${id}`}>What kind of goal</Label>
          <ChipGroup label="What kind of goal" value={bucket} onChange={setBucket} options={BUCKETS} className={CHIPS} />
          <p className="m-0 text-body-sm text-muted-foreground">{BUCKET_NOTE[bucket]}</p>
        </div>
      )}
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`goal-date-${id}`}>{bucket === "wants" ? "By" : "By (optional)"}</Label>
        <Input id={`goal-date-${id}`} type="date" value={date} onChange={(e) => setDate(e.target.value)} />
      </div>
      <div className="grid grid-cols-2 gap-3">
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor={`goal-priority-${id}`}>Priority</Label>
          <Select id={`goal-priority-${id}`} value={priority} onChange={(e) => setPriority(e.target.value)}>
            {[1, 2, 3, 4, 5].map((p) => (
              <option key={p} value={p}>
                {p === 1 ? "1 (first)" : p === 5 ? "5 (last)" : p}
              </option>
            ))}
          </Select>
        </div>
        {!emergency && (
          <div className="flex min-w-0 flex-col gap-1.5">
            <Label htmlFor={`goal-repeat-${id}`}>Comes round again</Label>
            <Select id={`goal-repeat-${id}`} value={repeat} onChange={(e) => setRepeat(e.target.value)}>
              <option value="">No, once</option>
              {REPEATS.map((m) => (
                <option key={m} value={m}>
                  {repeatLabel(m)}
                </option>
              ))}
            </Select>
          </div>
        )}
      </div>
      {bucket === "needs" && (
        <label className="flex min-h-11 items-center gap-2 text-body-md">
          <input type="checkbox" checked={safetyNet} onChange={(e) => setSafetyNet(e.target.checked)} />
          Part of the safety net
        </label>
      )}
      {!initial && bucket === "needs" && !hasEmergency && (
        <label className="flex min-h-11 items-center gap-2 text-body-md">
          <input type="checkbox" checked={isEmergency} onChange={(e) => setIsEmergency(e.target.checked)} />
          This is my emergency fund
        </label>
      )}
      {bucket === "needs" && (
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={`goal-account-${id}`}>Held in</Label>
          <Select id={`goal-account-${id}`} value={accountId} onChange={(e) => setAccountId(e.target.value)}>
            <option value="">No set account</option>
            {(accounts ?? []).map((a) => (
              <option key={a.account_id} value={a.account_id}>
                {a.name}
              </option>
            ))}
          </Select>
        </div>
      )}
      <div className="flex flex-col gap-1.5">
        <Label id={`goal-hold-${id}`}>Where its money waits</Label>
        <ChipGroup
          label="Where its money waits"
          className={CHIPS}
          value={hold}
          onChange={setHold}
          options={[
            { value: "move", label: "Move to savings" },
            { value: "keep", label: "Keep in the spending account" },
          ]}
        />
      </div>
      {(error ?? save.error?.message) && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error ?? save.error?.message}
        </p>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <SaveAnyway write={save} />
        <Button type="submit" variant="solid" disabled={save.isPending}>
          {initial ? "Save goal" : "Add goal"}
        </Button>
      </div>
    </form>
  );
}
