import { useState, type FormEvent } from "react";

import { AskForm } from "@/components/ui/ask-form";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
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
 * comes back as its own message. `isFirst` (no figure yet) offers the starting-balance box.
 */
export function SnapshotForm({ cardId, isFirst }: { cardId: string; isFirst: boolean }) {
  const save = useRecordSnapshot();
  const [values, setValues] = useState(EMPTY);
  const [starting, setStarting] = useState(true);
  const [saved, setSaved] = useState(false);
  const ready = values.total_due.trim() !== "" && values.outstanding.trim() !== "";

  const submit = (e: FormEvent, close: () => void) => {
    e.preventDefault();
    if (!ready) return;
    const body: SnapshotPayload = { card_id: cardId, total_due: values.total_due, outstanding: values.outstanding };
    if (values.unbilled_spent.trim()) body.unbilled_spent = values.unbilled_spent;
    if (values.unbilled_credit.trim()) body.unbilled_credit = values.unbilled_credit;
    if (isFirst) body.starting_balance = starting;
    setSaved(false);
    save.submit(body, () => {
      setValues(EMPTY);
      setSaved(true);
      close();
    });
  };

  return (
    <section aria-labelledby="record-h" className="flex flex-col gap-3">
      <SectionHead id="record-h" title="Record today's figures" note="as the bank app shows them, in ₹" />
      <Panel as="div">
        <AskForm label="Type them in" startOpen={isFirst} plus={false}>
          {(close) => (
        <form aria-label="Record today's figures" onSubmit={(e) => submit(e, close)} className="flex flex-col gap-4" noValidate>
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
                    setSaved(false);
                  }}
                />
              </div>
            ))}
          </div>
          <p className="m-0 text-body-sm text-muted-foreground">The two not-yet-billed figures can stay blank.</p>
          {isFirst && (
            <label className="flex items-start gap-2 text-body-md text-foreground">
              <input type="checkbox" className="mt-1 accent-foreground" checked={starting} onChange={(e) => setStarting(e.target.checked)} />
              <span>This is what I owed before joy tracked the card</span>
            </label>
          )}
          <div className="flex flex-wrap items-center gap-3">
            <button type="submit" className={pillClass} disabled={!ready || save.isPending}>
              Record
            </button>
          </div>
          {save.error && (
            <p role="alert" className="m-0 text-body-sm text-accent-red">
              {save.error.message}
            </p>
          )}
        </form>
          )}
        </AskForm>
        {saved && (
          <p role="status" className="surface-enter m-0 mt-3 text-body-sm text-muted-foreground">
            Recorded.
          </p>
        )}
      </Panel>
    </section>
  );
}
