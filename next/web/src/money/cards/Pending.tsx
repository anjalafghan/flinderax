import { useState, type FormEvent } from "react";

import { Input } from "@/components/ui/input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import type { PendingPayload, PendingRow } from "@/services/generated";
import { inr } from "../format";
import { moneyKeys, useWrite } from "../api";

const fieldClass = "flex min-w-0 flex-col gap-1 text-label-sm text-muted-foreground";

const useAddPending = () => useWrite<PendingPayload>("/api/card/pending/create", [moneyKeys.cards]);
const useClearPending = () => useWrite<{ charge_id: string }>("/api/card/pending/clear", [moneyKeys.cards]);

function Charge({ c }: { c: PendingRow }) {
  const clear = useClearPending();
  return (
    <li aria-label={c.label} className="flex flex-wrap items-center justify-between gap-3 border-b border-separator py-2 last:border-b-0">
      <div className="flex min-w-0 flex-col">
        <span className="truncate text-body-md text-foreground">{c.label}</span>
        {c.stale && <span className="text-body-sm text-muted-foreground">Older than a month: not counted</span>}
        {clear.error && (
          <span role="alert" className="text-body-sm text-accent-red">
            {clear.error.message}
          </span>
        )}
      </div>
      <div className="flex items-center gap-3">
        <span className="font-mono tabular-nums text-foreground">{inr(c.amount_paise)}</span>
        <button type="button" className={pillClass} disabled={clear.isPending} onClick={() => clear.submit({ charge_id: c.charge_id })}>
          Clear
        </button>
      </div>
    </li>
  );
}

/**
 * A card's charges not billed yet (restore A31): a hold or an order the bank app doesn't show yet,
 * counted toward the next bill until cleared (when it posts, or is dropped). The amount goes to the
 * server as typed; the list and what is left out come from the card's breakdown.
 */
export function Pending({ cardId, charges, stalePaise }: { cardId: string; charges: PendingRow[]; stalePaise: number }) {
  const add = useAddPending();
  const [label, setLabel] = useState("");
  const [amount, setAmount] = useState("");
  const ready = label.trim() !== "" && amount.trim() !== "" && !add.isPending;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!ready) return;
    add.submit({ card_id: cardId, label: label.trim(), amount: amount.trim() }, () => (setLabel(""), setAmount("")));
  };
  return (
    <section aria-labelledby="pending-h" className="flex flex-col gap-3">
      <SectionHead id="pending-h" title="Not billed yet" />
      <Panel as="div" className="flex flex-col gap-4">
        {charges.length === 0 ? (
          <p className="m-0 text-body-md text-muted-foreground">Nothing waiting to be billed.</p>
        ) : (
          <ul aria-label="Charges not billed yet" className="m-0 list-none p-0">
            {charges.map((c) => (
              <Charge key={c.charge_id} c={c} />
            ))}
          </ul>
        )}
        {stalePaise > 0 && <p className="m-0 text-body-sm text-muted-foreground">{inr(stalePaise)} is older than a month and left out of the next bill. Clear what has posted.</p>}
        <form aria-label="Add a charge not billed yet" onSubmit={submit} className="flex flex-wrap items-end gap-3">
          <label className={`${fieldClass} flex-1`}>
            What it was
            <Input maxLength={80} value={label} onChange={(e) => setLabel(e.target.value)} />
          </label>
          <label className={fieldClass}>
            Amount (₹)
            <Input inputMode="decimal" autoComplete="off" className="w-36 font-mono tabular-nums" value={amount} onChange={(e) => setAmount(e.target.value)} />
          </label>
          <button type="submit" className={pillClass} disabled={!ready}>
            Add
          </button>
        </form>
        {add.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {add.error.message}
          </p>
        )}
      </Panel>
    </section>
  );
}
