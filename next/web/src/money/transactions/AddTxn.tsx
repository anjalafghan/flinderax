import { useState, type FormEvent } from "react";

import { Input } from "@/components/ui/input";
import { Panel, pillClass } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import { Select } from "@/components/ui/select";
import type { CreateTxn } from "@/services/generated";
import { useAccounts, useCards } from "../api";
import { CATEGORIES } from "./categories";
import { todayIst } from "@/utils/day";
import { useCreateTxn } from "./api";

const fieldClass = "flex min-w-0 flex-col gap-1 text-label-sm text-muted-foreground";

/**
 * "Add a transaction": cash paid or received, or a card entry, typed by hand. The amount goes to the
 * server as typed (it turns rupees into paise). Bank accounts are not offered: their payments come by
 * text or statement, and a hand-typed twin would be counted twice (preflight F-I6).
 */
export function AddTxn() {
  const [open, setOpen] = useState(false);
  const [added, setAdded] = useState(false);
  if (!open)
    return (
      <div className="flex flex-wrap items-center gap-3">
        <button type="button" className={pillClass} onClick={() => (setOpen(true), setAdded(false))}>
          Add a transaction
        </button>
        {added && (
          <p role="status" className="surface-enter m-0 text-body-sm text-muted-foreground">
            Added.
          </p>
        )}
      </div>
    );
  return <Form onClose={(done) => (setOpen(false), setAdded(done))} />;
}

function Form({ onClose }: { onClose: (added: boolean) => void }) {
  const accounts = useAccounts();
  const cards = useCards();
  const create = useCreateTxn();
  const [day, setDay] = useState(todayIst);
  const [direction, setDirection] = useState<"debit" | "credit">("debit");
  const [amount, setAmount] = useState("");
  const [payee, setPayee] = useState("");
  const [category, setCategory] = useState("food");
  const [picked, setPicked] = useState("");
  const options = [
    ...(accounts.data ?? []).filter((a) => a.kind === "cash").map((a) => ({ value: `account:${a.account_id}`, label: a.name })),
    ...(cards.data?.cards ?? []).map((c) => ({ value: `card:${c.card_id}`, label: c.card_name })),
  ];
  // The cash account (listed first) until something else is picked.
  const target = picked || options[0]?.value || "";
  const ready = amount.trim() !== "" && day !== "" && !create.isPending;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!ready) return;
    const body: CreateTxn = { occurred_on: day, direction, amount: amount.trim(), category };
    if (payee.trim()) body.merchant = payee.trim();
    const id = target.slice(target.indexOf(":") + 1);
    if (target.startsWith("account:")) body.account_id = id;
    if (target.startsWith("card:")) body.card_id = id;
    create.submit(body, () => onClose(true));
  };
  return (
    <Panel as="div" className="surface-enter">
      <form aria-label="Add a transaction" onSubmit={submit} className="flex flex-col gap-4">
        <div className={segBarClass} role="group" aria-label="Paid or received">
          {(["debit", "credit"] as const).map((d) => (
            <button key={d} type="button" aria-pressed={direction === d} className={segItemClass(direction === d)} onClick={() => setDirection(d)}>
              {d === "debit" ? "Paid" : "Received"}
            </button>
          ))}
        </div>
        <div className="grid gap-3 sm:grid-cols-2">
          <label className={fieldClass}>
            Day
            <Input type="date" value={day} max={todayIst()} onChange={(e) => setDay(e.target.value)} />
          </label>
          <label className={fieldClass}>
            Amount (₹)
            <Input inputMode="decimal" autoComplete="off" value={amount} onChange={(e) => setAmount(e.target.value)} className="font-mono tabular-nums" />
          </label>
          <label className={fieldClass}>
            Payee
            <Input value={payee} maxLength={120} onChange={(e) => setPayee(e.target.value)} />
          </label>
          <label className={fieldClass}>
            Category
            <Select value={category} onChange={(e) => setCategory(e.target.value)}>
              {CATEGORIES.map((c) => (
                <option key={c.value} value={c.value}>
                  {c.label}
                </option>
              ))}
            </Select>
          </label>
          <label className={fieldClass}>
            Account or card
            <Select value={target} onChange={(e) => setPicked(e.target.value)}>
              {options.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </Select>
          </label>
        </div>
        {options.length === 0 && accounts.data && cards.data && (
          <p className="m-0 text-body-sm text-muted-foreground">Add a cash account or a card first: bank payments come by text or statement.</p>
        )}
        {create.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {create.error.message}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          <button type="submit" className={pillClass} disabled={!ready}>
            Add
          </button>
          <button type="button" className={pillClass} onClick={() => onClose(false)}>
            Cancel
          </button>
        </div>
      </form>
    </Panel>
  );
}
