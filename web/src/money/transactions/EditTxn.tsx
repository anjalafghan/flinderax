import { useState, type FormEvent } from "react";

import { Input } from "@/components/ui/input";
import { pillClass } from "@/components/ui/panel";
import type { TxnRow, UpdateTxn } from "@/services/generated";
import { paiseToInput } from "@/utils/money";
import { todayIst } from "@/utils/day";
import { useUpdateTxn } from "./api";

const fieldClass = "flex min-w-0 flex-col gap-1 text-label-sm text-muted-foreground";

/**
 * Fix a payment typed by hand: its amount (sent as typed, the server reads the rupees), day and payee,
 * in one write. Only what changed is sent. A bank's own rows keep the bank's figures.
 */
export function EditTxn({ t, payee, onClose }: { t: TxnRow; payee: string; onClose: () => void }) {
  const update = useUpdateTxn();
  const [amount, setAmount] = useState(() => paiseToInput(t.amount_paise));
  const [day, setDay] = useState(t.occurred_on.slice(0, 10));
  const [merchant, setMerchant] = useState(t.merchant ?? "");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const body: UpdateTxn = { txn_id: t.txn_id };
    if (amount.trim() !== paiseToInput(t.amount_paise)) body.amount = amount.trim();
    if (day !== t.occurred_on.slice(0, 10)) body.occurred_on = day;
    if (merchant.trim() && merchant.trim() !== (t.merchant ?? "")) body.merchant = merchant.trim();
    if (Object.keys(body).length === 1) return onClose();
    update.submit(body, onClose);
  };
  return (
    <form aria-label={`Fix ${payee}`} onSubmit={submit} className="surface-enter flex flex-col gap-3">
      <div className="grid gap-3 sm:grid-cols-3">
        <label className={fieldClass}>
          Amount (₹)
          <Input inputMode="decimal" autoComplete="off" value={amount} onChange={(e) => setAmount(e.target.value)} className="font-mono tabular-nums" />
        </label>
        <label className={fieldClass}>
          Day
          <Input type="date" value={day} max={todayIst()} onChange={(e) => setDay(e.target.value)} />
        </label>
        <label className={fieldClass}>
          Payee
          <Input value={merchant} maxLength={120} onChange={(e) => setMerchant(e.target.value)} />
        </label>
      </div>
      {update.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {update.error.message}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <button type="submit" className={pillClass} disabled={update.isPending || amount.trim() === "" || day === ""}>
          Save
        </button>
        <button type="button" className={pillClass} onClick={onClose}>
          Cancel
        </button>
      </div>
    </form>
  );
}
