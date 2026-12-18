import { useId, useState, type FormEvent } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, pillClass, SectionHead } from "@/components/ui/panel";
import type { PendingRow } from "@/services/generated";
import { cn } from "@/utils/cn";
import { formatPaiseFixed } from "@/utils/money";
import { useClearPending, useCreatePending } from "./api";
import { Labelled } from "@/components/ui/labelled";
import { buttonPad } from "./styles";

function PendingForm({ cardId, onDone }: { cardId: string; onDone: () => void }) {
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
    create.submit({ card_id: cardId, label: label.trim(), amount: amount.trim() }, onDone);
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
      <div className="flex flex-wrap gap-2">
        <button type="submit" className={cn(pillClass, buttonPad())} disabled={create.isPending}>
          {create.isPending ? "Saving…" : "Add charge"}
        </button>
        <button type="button" className={cn(pillClass, buttonPad())} onClick={onDone}>
          Cancel
        </button>
      </div>
    </form>
  );
}

/**
 * Card spends the bank has not posted yet. They count toward the next bill until they post; an old
 * one stops counting (shown as old) but stays here until cleared.
 */
export function Pending({ cardId, charges, stalePaise }: { cardId: string; charges: PendingRow[]; stalePaise: number }) {
  const clear = useClearPending();
  const [adding, setAdding] = useState(false);
  return (
    <section aria-labelledby="pending-h" className="flex flex-col gap-3">
      <SectionHead id="pending-h" title="Not posted yet" note={charges.length === 1 ? "1 charge" : `${charges.length} charges`} />
      <Panel as="div" className="flex flex-col gap-3">
        {charges.length === 0 && !adding && <p className="m-0 text-body-md text-muted-foreground">Nothing waiting to post.</p>}
        {charges.length > 0 && (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {charges.map((c) => (
              <li key={c.charge_id} className="flex flex-wrap items-center gap-x-3 gap-y-2 py-2.5">
                <div className="flex min-w-40 flex-1 flex-col">
                  <span className="text-body-md text-foreground">{c.label}</span>
                  {c.stale && <span className="text-body-sm text-muted-foreground">Old: not counted in the next bill</span>}
                </div>
                <span className="font-mono text-metric-md tabular-nums text-foreground">{formatPaiseFixed(c.amount_paise)}</span>
                <Button size="sm" variant="secondary" disabled={clear.isPending} aria-label={`Clear ${c.label}`} onClick={() => clear.submit({ charge_id: c.charge_id })}>
                  Clear
                </Button>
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
        {adding ? (
          <PendingForm cardId={cardId} onDone={() => setAdding(false)} />
        ) : (
          <div>
            <button type="button" className={cn(pillClass, buttonPad())} onClick={() => setAdding(true)}>
              Add a charge
            </button>
          </div>
        )}
      </Panel>
    </section>
  );
}
