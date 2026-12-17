import { Lock } from "lucide-react";
import { useState, type FormEvent } from "react";

import { Chip, pillClass } from "@/components/ui/panel";
import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import type { TxnRow as Txn, UpdateTxn } from "@/services/generated";
import { paiseToInput, toPaise } from "@/utils/money";
import { inr, shortDate } from "../format";
import { RowPicker } from "../picker/RowPicker";
import { todayIst } from "@/utils/day";
import { payeeOf, sourceLabel, useDeleteTxn, useUpdateTxn } from "./api";
import { CATEGORIES, categoryLabel } from "./categories";

/**
 * One transaction: the payee and its note, the amount, where it was paid from, its category (choosing
 * one files it by hand, which locks it), a one-tap suggestion when the server has one ("Office
 * travel?"), what kind of row it is, and Delete for a row typed by hand.
 */
export function TxnRow({ t }: { t: Txn }) {
  const update = useUpdateTxn();
  const remove = useDeleteTxn();
  const [asking, setAsking] = useState(false);
  const [editing, setEditing] = useState(false);
  // "Remember for this payee": the next re-file also keeps a rule for the payee.
  const [remember, setRemember] = useState(false);
  const payee = payeeOf(t);
  // Until the list comes back, the select shows what was chosen.
  const [chosen, setChosen] = useState<string | null>(null);
  // A refused re-file shows the row as it is.
  const mine = update.error ? null : chosen;
  const category = mine ?? t.category;
  const locked = t.category_locked || mine !== null;
  const credit = t.direction === "credit";
  // A bank row is asked "what was it?" with the picker (S5-R7); its category chips come with it.
  const picked = !credit && (t.account_side === "spending" || t.account_side === "card");
  // Filing is undone by filing the row back under what it was.
  const fileTo = (value: string, back: string | null) => {
    setChosen(value);
    const body: UpdateTxn = { txn_id: t.txn_id, category: value };
    // An undo (back === null) never makes a rule.
    if (remember && back !== null && t.merchant?.trim()) body.remember = true;
    update.submit(body, () => {
      if (back !== null)
        toast(`Filed under ${categoryLabel(value)}`, { action: { label: "Undo", onClick: () => fileTo(back, null) } });
    });
  };
  const refile = (value: string) => fileTo(value, category);
  const error = update.error ?? remove.error;
  return (
    <li aria-label={payee} className="flex flex-col gap-2 border-b border-separator py-3 last:border-b-0">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-0.5">
          <p className="m-0 truncate text-label-md text-foreground">{payee}</p>
          {t.note && <p className="m-0 truncate text-body-sm text-muted-foreground">{t.note}</p>}
          <p className="m-0 flex flex-wrap gap-1.5 text-body-sm text-muted-foreground">
            <span>{shortDate(t.occurred_on)}</span>
            {t.source_name && (
              <>
                <span aria-hidden>·</span>
                <span>{t.source_name}</span>
              </>
            )}
          </p>
        </div>
        <p className="m-0 shrink-0 font-mono text-metric-md tabular-nums text-foreground">
          {credit ? "+" : "−"}
          {inr(t.amount_paise)}
        </p>
      </div>
      <RowPicker t={t} payee={payee} category={category} pending={update.isPending} onFile={refile} />
      <div className="flex flex-wrap items-center gap-2">
        {!picked && (
          <Select
            aria-label={`Category for ${payee}`}
            value={category}
            onChange={(e) => refile(e.target.value)}
            disabled={update.isPending}
            className="h-11 w-auto min-w-40 md:h-9 text-label-md md:text-label-md"
          >
            {/* A category this list doesn't know is still shown as it is. */}
            {!CATEGORIES.some((c) => c.value === category) && <option value={category}>{categoryLabel(category)}</option>}
            {CATEGORIES.map((c) => (
              <option key={c.value} value={c.value}>
                {c.label}
              </option>
            ))}
          </Select>
        )}
        {/* O-5: only a suggestion; one tap files this row (and the payee's next ones). */}
        {!picked && t.suggested_category && mine === null && t.suggested_category !== t.category && (
          <button type="button" className={pillClass} disabled={update.isPending} onClick={() => refile(t.suggested_category!)}>
            {categoryLabel(t.suggested_category)}?
          </button>
        )}
        {!picked && t.merchant?.trim() && (
          <label className="flex min-h-11 items-center gap-1.5 text-body-sm text-muted-foreground">
            <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
            Remember for this payee
          </label>
        )}
        {locked && (
          <span role="img" aria-label="Category fixed by hand" title="Category fixed by hand" className="inline-flex text-muted-foreground">
            <Lock aria-hidden className="h-3.5 w-3.5" />
          </span>
        )}
        <Chip>{sourceLabel(t)}</Chip>
        {t.source === "manual" && !asking && !editing && (
          <span className="ml-auto flex gap-2">
            <button type="button" className={pillClass} onClick={() => setEditing(true)}>
              Edit
            </button>
            <button type="button" className={pillClass} onClick={() => setAsking(true)}>
              Delete
            </button>
          </span>
        )}
      </div>
      {editing && <EditTxn t={t} onDone={() => setEditing(false)} />}
      {asking && (
        <div role="group" aria-label="Delete this transaction" className="surface-enter flex flex-wrap items-center gap-2">
          <p className="m-0 text-body-sm text-foreground">Delete this transaction? Its balance change goes too.</p>
          <button type="button" className={pillClass} disabled={remove.isPending} onClick={() => remove.submit({ txn_id: t.txn_id })}>
            Yes, delete
          </button>
          <button type="button" className={pillClass} onClick={() => setAsking(false)}>
            Keep it
          </button>
        </div>
      )}
      {error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error.message}
        </p>
      )}
    </li>
  );
}

/** Fix a hand-typed row's payee, amount or day. Only what changed is sent. */
function EditTxn({ t, onDone }: { t: Txn; onDone: () => void }) {
  const update = useUpdateTxn();
  const [payee, setPayee] = useState(t.merchant ?? "");
  const [amount, setAmount] = useState(paiseToInput(t.amount_paise));
  const [day, setDay] = useState(t.occurred_on.slice(0, 10));
  const paise = toPaise(amount);
  const valid = paise !== null && paise > 0 && day !== "";
  const save = (e: FormEvent) => {
    e.preventDefault();
    if (!valid) return;
    const body: UpdateTxn = { txn_id: t.txn_id };
    if (payee.trim() !== (t.merchant ?? "").trim()) body.merchant = payee.trim();
    if (paise !== t.amount_paise) body.amount_paise = paise;
    if (day !== t.occurred_on.slice(0, 10)) body.occurred_on = day;
    if (Object.keys(body).length === 1) return onDone();
    update.submit(body, onDone);
  };
  return (
    <form aria-label="Edit this transaction" onSubmit={save} className="surface-enter flex flex-wrap items-end gap-2">
      <label className="flex flex-col gap-1 text-label-md text-foreground">
        Payee
        <Input value={payee} maxLength={120} onChange={(e) => setPayee(e.target.value)} />
      </label>
      <label className="flex flex-col gap-1 text-label-md text-foreground">
        Amount (₹)
        <MoneyInput value={amount} onChange={(e) => setAmount(e.target.value)} />
      </label>
      <label className="flex flex-col gap-1 text-label-md text-foreground">
        Day
        <Input type="date" value={day} max={todayIst()} onChange={(e) => setDay(e.target.value)} />
      </label>
      <button type="submit" className={pillClass} disabled={!valid || update.isPending}>
        Save
      </button>
      <button type="button" className={pillClass} onClick={onDone}>
        Cancel
      </button>
      {update.error && (
        <p role="alert" className="m-0 w-full text-body-sm text-accent-red">
          {update.error.message}
        </p>
      )}
    </form>
  );
}
