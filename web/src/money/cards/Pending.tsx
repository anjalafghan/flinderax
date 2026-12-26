import { useId, useState, type FormEvent, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import type { PendingRow } from "@/services/generated";
import { formatPaiseFixed } from "@/utils/money";
import { useClearPending, useCreatePending } from "./api";
import { Labelled } from "@/components/ui/labelled";

export function PendingForm({ cardId, onDone, which }: { cardId: string; onDone: () => void; which?: ReactNode }) {
  const create = useCreatePending();
  const ids = useId();
  const [label, setLabel] = useState("");
  const [amount, setAmount] = useState("");
  const [typed, setTyped] = useState<{ field: string; message: string } | null>(null);
  const errorFor = (f: string) => (typed?.field === f ? typed.message : null);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (create.isPending) return;
    if (!label.trim()) return setTyped({ field: "label", message: "Say what it was for" });
    if (!amount.trim()) return setTyped({ field: "amount", message: "Type the amount in rupees, like 1,499" });
    setTyped(null);
    // Rupees as typed: the server turns them into paise (`validate::paise_from_text`).
    create.submit({ card_id: cardId, label: label.trim(), amount: amount.trim() }, () => {
      toast.success("Saved");
      onDone();
    });
  };

  return (
    <form
      aria-label="Add a charge not posted yet"
      onSubmit={submit}
      onChange={() => {
        setTyped(null);
        if (create.error) create.reset();
      }}
      noValidate
      className="flex flex-col gap-4"
    >
      {which}
      <Labelled id={`${ids}-label`} label="What for" error={errorFor("label")}>
        {(p) => <Input {...p} value={label} maxLength={100} placeholder="Dinner, petrol" onChange={(e) => setLabel(e.target.value)} />}
      </Labelled>
      <Labelled id={`${ids}-amount`} label="Amount (₹)" error={errorFor("amount")}>
        {(p) => <MoneyInput {...p} value={amount} onChange={(e) => setAmount(e.target.value)} className="font-mono" />}
      </Labelled>
      {create.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {create.error.message}
        </p>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" variant="solid" disabled={create.isPending}>
          {create.isPending ? "Saving…" : "Add charge"}
        </Button>
      </div>
    </form>
  );
}

/**
 * Card spends the bank has not posted yet. They count toward the next bill until they post; an old
 * one stops counting (shown as old) but stays here until cleared. A charge has nothing to edit, so its
 * row holds Clear.
 */
export function Pending({ charges, stalePaise }: { charges: PendingRow[]; stalePaise: number }) {
  const clear = useClearPending();
  return (
    <section aria-labelledby="pending-h" className="flex flex-col gap-3">
      <SectionHead id="pending-h" title="Not posted yet" note={charges.length === 1 ? "1 charge" : `${charges.length} charges`} />
      <Panel as="div" className="flex flex-col gap-3">
        {charges.length === 0 && <p className="m-0 text-body-md text-muted-foreground">Nothing waiting to post.</p>}
        {charges.length > 0 && (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {charges.map((c) => (
              <li key={c.charge_id} className="flex flex-wrap items-center gap-x-3 gap-y-2 py-2.5">
                <div className="flex min-w-40 flex-1 flex-col">
                  <span className="text-body-md text-foreground">{c.label}</span>
                  {c.stale && <span className="text-body-sm text-muted-foreground">Old: not counted in the next bill</span>}
                </div>
                <span className="font-mono text-metric-md tabular-nums text-foreground">{formatPaiseFixed(c.amount_paise)}</span>
                <ConfirmButton size="sm" className="min-h-11" disabled={clear.isPending} confirmLabel="Clear this charge?" onConfirm={() => clear.submit({ charge_id: c.charge_id })}>
                  Clear<span className="sr-only"> {c.label}</span>
                </ConfirmButton>
              </li>
            ))}
          </ul>
        )}
        {stalePaise > 0 && <p className="m-0 text-body-sm text-muted-foreground">{formatPaiseFixed(stalePaise)} is old and left out of the next bill.</p>}
        {clear.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {clear.error.message}
          </p>
        )}
      </Panel>
    </section>
  );
}
