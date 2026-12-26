import { useState, type FormEvent, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { toast } from "@/components/ui/toast";
import type { SnapshotPayload } from "@/services/generated";
import { useRecordSnapshot } from "./api";

const FIELDS = [
  { key: "total_due", label: "Statement due" },
  { key: "outstanding", label: "Outstanding" },
  { key: "unbilled_spent", label: "Spent, not yet billed" },
  { key: "unbilled_credit", label: "Credits, not yet billed" },
] as const;

type Key = (typeof FIELDS)[number]["key"];
const EMPTY: Record<Key, string> = { total_due: "", outstanding: "", unbilled_spent: "", unbilled_credit: "" };

/**
 * "Record today's figures": the bank app's numbers for a card, in rupees as typed. The text goes to
 * the server unchanged and the server reads it (`paise_from_text`, F-I5), so a figure it can't read
 * comes back as its own message. `isFirst` (no figure yet) offers the starting-balance box; undefined
 * while that is not known, and Record waits.
 */
export function SnapshotForm({ cardId, isFirst, onDone, which }: { cardId: string; isFirst: boolean | undefined; onDone: () => void; which?: ReactNode }) {
  const save = useRecordSnapshot();
  const [values, setValues] = useState(EMPTY);
  const [starting, setStarting] = useState(true);
  const ready = isFirst !== undefined && values.total_due.trim() !== "" && values.outstanding.trim() !== "";

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!ready || save.isPending) return;
    const body: SnapshotPayload = { card_id: cardId, total_due: values.total_due, outstanding: values.outstanding };
    if (values.unbilled_spent.trim()) body.unbilled_spent = values.unbilled_spent;
    if (values.unbilled_credit.trim()) body.unbilled_credit = values.unbilled_credit;
    if (isFirst) body.starting_balance = starting;
    save.submit(body, () => {
      toast.success("Saved");
      onDone();
    });
  };

  return (
    <form aria-label="Record today's figures" onSubmit={submit} className="flex flex-col gap-4" noValidate>
      {which}
      <p className="m-0 text-body-sm text-muted-foreground">As the bank app shows them, in ₹.</p>
      <div className="grid gap-3 sm:grid-cols-2">
        {FIELDS.map((f) => (
          <div key={f.key} className="flex flex-col gap-1">
            <Label htmlFor={`snap-${f.key}`}>{f.label}</Label>
            <Input
              id={`snap-${f.key}`}
              inputMode="decimal"
              autoComplete="off"
              className="font-mono tabular-nums"
              value={values[f.key]}
              onChange={(e) => {
                const v = e.target.value;
                setValues((old) => ({ ...old, [f.key]: v }));
              }}
            />
          </div>
        ))}
      </div>
      <p className="m-0 text-body-sm text-muted-foreground">The two not-yet-billed figures can stay blank.</p>
      {isFirst && (
        <label className="flex min-h-11 items-center gap-2 text-body-md text-foreground">
          <input type="checkbox" className="h-5 w-5 accent-foreground" checked={starting} onChange={(e) => setStarting(e.target.checked)} />
          <span>This is what I owed before joy tracked the card</span>
        </label>
      )}
      {save.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {save.error.message}
        </p>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" variant="solid" disabled={!ready || save.isPending}>
          Record
        </Button>
      </div>
    </form>
  );
}
