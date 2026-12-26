import { Lock } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";

import { Button } from "@/components/ui/button";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { Chip, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { Sheet } from "@/components/ui/sheet";
import { toast } from "@/components/ui/toast";
import { OtherActions } from "@/components/ui/unsaved";
import type { TxnRow as Txn, UpdateTxn } from "@/services/generated";
import { todayIst } from "@/utils/day";
import { paiseToInput } from "@/utils/money";
import { inr } from "../format";
import { GroceryAction } from "../Groceries";
import { payeeName } from "../payee";
import { RowPicker } from "../picker/RowPicker";
import { SaveAnyway } from "../SaveAnyway";
import { payeeOf, sourceLabel, useDeleteTxn, useUpdateTxn } from "./api";
import { CATEGORIES, categoryLabel } from "./categories";
import { CategoryOptions } from "./CategoryOptions";

const fieldClass = "flex min-w-0 flex-col gap-1 text-label-sm text-muted-foreground";
const FUNDABLE = ["gifts", "travel", "personal_care", "shopping", "food", "household", "health"];
const EXTRA = ["donation", "office_travel", "bills", "fees"];

/** A category this list doesn't know is still offered as it is. */
function Categories({ current }: { current: string }) {
  return (
    <>
      {!CATEGORIES.some((c) => c.value === current) && <option value={current}>{categoryLabel(current)}</option>}
      <CategoryOptions />
    </>
  );
}

/**
 * Everything that can be done with one payment: remember its payee, file it, say where the money came
 * from, and (typed by hand) fix or delete it. The fields start from the payment as it was when the form
 * opened, so a refetch never takes typed text away. While they hold unsaved changes, the other actions
 * wait, since each of them closes the form.
 */
export function TxnForm({ t, onDone, onDirty }: { t: Txn; onDone: () => void; onDirty?: (dirty: boolean) => void }) {
  const update = useUpdateTxn();
  const remove = useDeleteTxn();
  const [start] = useState(t);
  const [amount, setAmount] = useState(() => paiseToInput(start.amount_paise));
  const [day, setDay] = useState(start.occurred_on.slice(0, 10));
  const [merchant, setMerchant] = useState(start.merchant ?? "");
  const [field, setField] = useState(start.category);
  const [remember, setRemember] = useState(false);
  // Until the list comes back, the select shows what was chosen.
  const [chosen, setChosen] = useState<string | null>(null);
  const payee = payeeOf(start);
  const mine = update.error ? null : chosen;
  const category = mine ?? t.category;
  const credit = t.direction === "credit";
  const typed = t.source === "manual";
  // A card entry's amount and day come from the card's figures: the server refuses a change.
  const dated = typed && !t.card_id;
  // A bank or card row is asked "what was it?" with the picker (S5-R7); its category chips come with it.
  const picked = !credit && (t.account_side === "spending" || t.account_side === "card");
  const categoryField = typed && !picked;
  const dirty =
    typed &&
    (merchant.trim() !== (start.merchant ?? "") ||
      (categoryField && field !== start.category) ||
      (dated && (amount.trim() !== paiseToInput(start.amount_paise) || day !== start.occurred_on.slice(0, 10))));
  useEffect(() => onDirty?.(dirty), [dirty, onDirty]);

  // Filing is undone by filing the row back under what it was.
  const fileTo = (value: string, back: string | null) => {
    setChosen(value);
    const keep = remember && back !== null;
    update.submit({ txn_id: t.txn_id, category: value, ...(keep ? { remember: true } : {}) }, (r) => {
      if (back === null) return;
      onDone();
      const others = r.recategorized > 0 ? `, and ${r.recategorized} ${r.recategorized === 1 ? "other" : "others"} from ${payeeName(payee)}` : "";
      toast(`Filed under ${categoryLabel(value)}${others}`, { action: { label: "Undo", onClick: () => fileTo(back, null) } });
    });
  };
  const refile = (value: string) => fileTo(value, category);
  const saved = () => {
    toast.success("Saved");
    onDone();
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (update.isPending) return;
    const body: UpdateTxn = { txn_id: t.txn_id };
    if (dated && amount.trim() !== paiseToInput(start.amount_paise)) body.amount = amount.trim();
    if (dated && day !== start.occurred_on.slice(0, 10)) body.occurred_on = day;
    if (merchant.trim() && merchant.trim() !== (start.merchant ?? "")) body.merchant = merchant.trim();
    if (categoryField && (field !== start.category || remember)) body.category = field;
    if (categoryField && remember) body.remember = true;
    if (Object.keys(body).length === 1) return onDone();
    update.submit(body, saved);
  };
  const error = update.error ?? remove.error;

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <p className="m-0 font-mono text-metric-md tabular-nums text-foreground">
          {credit ? "+" : "−"}
          {inr(t.amount_paise)}
        </p>
        <Chip>{sourceLabel(t)}</Chip>
        {(t.category_locked || mine !== null) && (
          <span role="img" aria-label="Category fixed by hand" title="Category fixed by hand" className="inline-flex text-muted-foreground">
            <Lock aria-hidden className="h-3.5 w-3.5" />
          </span>
        )}
        <p className="m-0 w-full break-words text-body-sm text-muted-foreground">{[t.source_name, t.note].filter(Boolean).join(" · ")}</p>
      </div>
      {t.merchant?.trim() && (
        <label className="flex min-h-11 items-center gap-2 text-body-md">
          <input type="checkbox" className="h-5 w-5 accent-foreground" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
          Remember for this payee
        </label>
      )}
      {typed && (
        <form aria-label={`Fix ${payee}`} onSubmit={submit} className="flex flex-col gap-3">
          {dated && (
            <div className="grid gap-3 sm:grid-cols-2">
              <label className={fieldClass}>
                Amount (₹)
                <Input inputMode="decimal" autoComplete="off" value={amount} onChange={(e) => setAmount(e.target.value)} className="font-mono tabular-nums" />
              </label>
              <label className={fieldClass}>
                Day
                <Input type="date" value={day} max={todayIst()} onChange={(e) => setDay(e.target.value)} />
              </label>
            </div>
          )}
          <label className={fieldClass}>
            Payee
            <Input value={merchant} maxLength={120} onChange={(e) => setMerchant(e.target.value)} />
          </label>
          {categoryField && (
            <label className={fieldClass}>
              Category
              <Select value={field} onChange={(e) => setField(e.target.value)}>
                <Categories current={start.category} />
              </Select>
            </label>
          )}
          <div className="flex flex-wrap justify-end gap-2">
            <SaveAnyway write={update} />
            <Button type="submit" variant="solid" disabled={update.isPending || (dated && (amount.trim() === "" || day === ""))}>
              Save
            </Button>
          </div>
        </form>
      )}
      <OtherActions waiting={dirty}>
        <div className="flex w-full min-w-0 flex-col items-start gap-4">
        {!categoryField && (
          <div className="w-full">
            <RowPicker t={t} payee={payee} category={category} pending={update.isPending || dirty} onFile={refile} onDone={onDone} />
          </div>
        )}
        {!typed && !picked && (
          <div className="flex flex-wrap items-center gap-2">
            <Select aria-label={`Category for ${payee}`} value={category} onChange={(e) => refile(e.target.value)} disabled={update.isPending} className="h-11 w-auto min-w-40">
              <Categories current={category} />
            </Select>
            {/* O-5: only a suggestion; one tap files this row (and the payee's next ones). */}
            {mine === null && t.suggested_category && t.suggested_category !== t.category && (
              <button type="button" className={pillClass} disabled={update.isPending} onClick={() => refile(t.suggested_category!)}>
                {categoryLabel(t.suggested_category)}?
              </button>
            )}
          </div>
        )}
        {(credit || category === "groceries") && <GroceryAction t={t} />}
        {!credit && t.account_side === "spending" && FUNDABLE.includes(category) && (
          <div className="flex flex-col items-start gap-2">
            <p className="m-0 text-body-sm text-muted-foreground">
              {t.savings_funded ? "Funded from savings. " : ""}Changing funding keeps the payment and its category, and only changes your personal allowance. No money moves.
            </p>
            <button type="button" className={pillClass} disabled={update.isPending} onClick={() => update.submit({ txn_id: t.txn_id, savings_funded: !t.savings_funded }, saved)}>
              {t.savings_funded ? "Return to Myself" : "Use unassigned savings"}
            </button>
          </div>
        )}
        {!credit && t.account_side === "spending" && EXTRA.includes(category) && (
          <button type="button" className={`${pillClass} self-start`} disabled={update.isPending} onClick={() => update.submit({ txn_id: t.txn_id, personal_extra: !t.personal_extra }, saved)}>
            {t.personal_extra ? "Paid from Myself · Return to plan" : "Extra · Pay from Myself"}
          </button>
        )}
        {typed && (
          <div className={picked ? "flex w-full border-t border-separator pt-4" : "flex"}>
            <ConfirmButton confirmLabel="Delete? Its balance change goes too" disabled={remove.isPending || dirty} onConfirm={() => remove.submit({ txn_id: t.txn_id }, onDone)}>
              Delete
            </ConfirmButton>
          </div>
        )}
        </div>
      </OtherActions>
      {error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error.message}
        </p>
      )}
    </div>
  );
}

/** The form in its own sheet, as a payment's row opens it. It asks before throwing typed text away. */
export function TxnSheet({ t, onClose }: { t: Txn; onClose: () => void }) {
  const [dirty, setDirty] = useState(false);
  return (
    <Sheet title={payeeName(payeeOf(t))} dirty={dirty} onClose={onClose}>
      <TxnForm t={t} onDone={onClose} onDirty={setDirty} />
    </Sheet>
  );
}
