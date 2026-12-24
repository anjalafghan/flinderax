import { GroceryAction } from "@/money/Groceries";
import { ChevronDown, Lock } from "lucide-react";
import { useId, useState } from "react";

import { Chip, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import type { TxnRow as Txn } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr } from "../format";
import { payeeName } from "../payee";
import { RowPicker } from "../picker/RowPicker";
import { payeeOf, sourceLabel, useDeleteTxn, useUpdateTxn } from "./api";
import { CATEGORIES, categoryLabel } from "./categories";
import { CategoryOptions } from "./CategoryOptions";
import { EditTxn } from "./EditTxn";

/**
 * One transaction on one row: the payee, where it was paid from, its category and the amount. The
 * category is the row's one control: a tap opens what can be done with it (file it, which locks it;
 * remember the payee; where the money came from; Edit and Delete for a row typed by hand), and filing
 * it closes the row again. The day is the list's heading. With `tick` the row is one to choose, not to open.
 */
export function TxnRow({ t, tick }: { t: Txn; tick?: { on: boolean; toggle: () => void } }) {
  const update = useUpdateTxn();
  const remove = useDeleteTxn();
  const [open, setOpen] = useState(false);
  const panel = useId();
  const [asking, setAsking] = useState(false);
  const [editing, setEditing] = useState(false);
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
    const keep = remember && back !== null;
    update.submit({ txn_id: t.txn_id, category: value, ...(keep ? { remember: true } : {}) }, (r) => {
      if (back === null) return;
      setOpen(false);
      const others = r.recategorized > 0 ? `, and ${r.recategorized} ${r.recategorized === 1 ? "other" : "others"} from ${payeeName(payee)}` : "";
      toast(`Filed under ${categoryLabel(value)}${others}`, { action: { label: "Undo", onClick: () => fileTo(back, null) } });
    });
  };
  const refile = (value: string) => fileTo(value, category);
  const error = update.error ?? remove.error;
  if (tick)
    return (
      <li aria-label={payee} className="border-b border-separator last:border-b-0">
        <label className="grid min-h-14 cursor-pointer grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-x-3 py-1.5">
          <input type="checkbox" className="h-5 w-5 accent-foreground" checked={tick.on} onChange={tick.toggle} aria-label={`Choose ${payee}, ${inr(t.amount_paise)}`} />
          <span className="flex min-w-0 flex-col">
            <span className="truncate text-label-md text-foreground">{payeeName(payee)}</span>
            <span className="truncate text-body-sm text-muted-foreground">{category === "uncategorized" ? "No category" : categoryLabel(category)}</span>
          </span>
          <span className="min-w-16 text-right font-mono text-metric-md tabular-nums text-foreground">
            {credit ? "+" : "−"}
            {inr(t.amount_paise)}
          </span>
        </label>
      </li>
    );
  return (
    <li aria-label={payee} className="border-b border-separator last:border-b-0">
      <div className="grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-3 py-1.5">
        <div className="flex min-w-0 flex-col">
          <p className="m-0 truncate text-label-md text-foreground" title={payee}>{payeeName(payee)}</p>
          <p className="m-0 truncate text-body-sm text-muted-foreground">{[t.source_name, t.note].filter(Boolean).join(" · ")}</p>
        </div>
        <button
          type="button"
          aria-expanded={open}
          aria-controls={panel}
          aria-label={`Category for ${payee}: ${category === "uncategorized" ? "not chosen" : categoryLabel(category)}`}
          onClick={() => setOpen(!open)}
          className="group inline-flex min-h-11 items-center"
        >
          <span
            className={cn(
              "inline-flex max-w-32 items-center gap-1 rounded-pill border px-2.5 py-1 text-label-sm transition-colors duration-180 ease-state group-hover:bg-raised sm:max-w-44",
              category === "uncategorized" ? "border-accent-amber text-foreground" : "border-separator text-foreground",
              open && "border-foreground",
            )}
          >
            <span className="truncate">{category === "uncategorized" ? "Choose" : categoryLabel(category)}</span>
            <ChevronDown aria-hidden className={cn("h-3 w-3 shrink-0", open && "rotate-180")} />
          </span>
        </button>
        <p className="m-0 min-w-16 text-right font-mono text-metric-md tabular-nums text-foreground">
          {credit ? "+" : "−"}
          {inr(t.amount_paise)}
        </p>
      </div>
      {error && !open && (
        <p role="alert" className="m-0 pb-2 text-body-sm text-accent-red">
          {error.message}
        </p>
      )}
      <div id={panel} hidden={!open}>
        {open && <div className="surface-enter flex flex-col gap-3 pb-4 pt-1">
      <RowPicker t={t} payee={payee} category={category} pending={update.isPending} onFile={refile} />
      {(credit || category === "groceries") && <GroceryAction t={t} />}
      {!credit && t.account_side === "spending" && ["gifts","travel","personal_care","shopping","food","household","health"].includes(category) && (
        <details><summary className="min-h-11 cursor-pointer py-3">{t.savings_funded ? "Funded from savings" : "Change funding"}</summary>
          <p>Keep the original debit and category. This changes your personal allowance usage only. No bank transfer or goal withdrawal is recorded.</p>
          <button type="button" className={pillClass} disabled={update.isPending}
            onClick={() => update.submit({txn_id:t.txn_id, savings_funded: !t.savings_funded})}>
            {t.savings_funded ? "Return to Myself" : "Use unassigned savings"}
          </button>
        </details>
      )}
      {!credit && t.account_side === "spending" && ["donation", "office_travel", "bills", "fees"].includes(category) && (
        <button type="button" className={pillClass} disabled={update.isPending}
          onClick={() => update.submit({ txn_id: t.txn_id, personal_extra: !t.personal_extra })}>
          {t.personal_extra ? "Paid from Myself · Return to plan" : "Extra · Pay from Myself"}
        </button>
      )}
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
            <CategoryOptions />
          </Select>
        )}
        {/* O-5: only a suggestion; one tap files this row (and the payee's next ones). */}
        {!picked && t.suggested_category && mine === null && t.suggested_category !== t.category && (
          <button type="button" className={pillClass} disabled={update.isPending} onClick={() => refile(t.suggested_category!)}>
            {categoryLabel(t.suggested_category)}?
          </button>
        )}
        {t.merchant?.trim() && (
          <label className="flex min-h-11 items-center gap-1.5 text-body-sm text-muted-foreground">
            <input type="checkbox" className="accent-foreground" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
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
            {/* A card entry's amount comes from the card's figures: delete it and add it again. */}
            {!t.card_id && (
              <button type="button" className={pillClass} onClick={() => setEditing(true)}>
                Edit
              </button>
            )}
            <button type="button" className={pillClass} onClick={() => setAsking(true)}>
              Delete
            </button>
          </span>
        )}
      </div>
      {editing && <EditTxn t={t} payee={payee} onClose={() => setEditing(false)} />}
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
        </div>}
      </div>
    </li>
  );
}
