import { useId, useState, type FormEvent } from "react";

import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { CardDetail } from "@/services/generated";
import { cn } from "@/utils/cn";
import { paiseToInput } from "@/utils/money";
import { useAccounts } from "@/money/api";
import { SaveAnyway } from "../SaveAnyway";
import { fromHex, toHex, useCreateCard, useUpdateCard, type CardBody } from "./api";
import { Labelled } from "@/components/ui/labelled";
import { buttonPad } from "./styles";

type Typed = { field: string; message: string };

/** A day of the month typed as text: blank is none, else 1 to 31. */
function dayOf(text: string): number | null | "bad" {
  const t = text.trim();
  if (t === "") return null;
  return /^\d{1,2}$/.test(t) && Number(t) >= 1 && Number(t) <= 31 ? Number(t) : "bad";
}

/**
 * Add a card, or edit one (`card`, pre-filled). The limit is typed in rupees and sent as typed
 * (`credit_limit`); the server turns it into paise, and its refusal is shown under the form. `onDone` runs once the save landed
 * (or on Cancel).
 */
export function CardForm({ card, onDone }: { card?: CardDetail; onDone: () => void }) {
  const accounts = useAccounts();
  const create = useCreateCard();
  const update = useUpdateCard();
  const write = card ? update : create;
  const ids = useId();

  const [name, setName] = useState(card?.card_name ?? "");
  const [bank, setBank] = useState(card?.card_bank ?? "");
  const [last4, setLast4] = useState(card?.last_4_digits ?? "");
  const [statementDay, setStatementDay] = useState(card?.statement_day ? String(card.statement_day) : "");
  const [dueDay, setDueDay] = useState(card?.due_day ? String(card.due_day) : "");
  const [limit, setLimit] = useState(card?.credit_limit_paise != null ? paiseToInput(card.credit_limit_paise) : "");
  const [payFrom, setPayFrom] = useState(card?.pay_from_account_id ?? "");
  const [primary, setPrimary] = useState(toHex(card?.card_primary_color ?? [0, 0, 0]));
  const [secondary, setSecondary] = useState(toHex(card?.card_secondary_color ?? [255, 255, 255]));
  const [typed, setTyped] = useState<Typed | null>(null);
  const errorFor = (f: string) => (typed?.field === f ? typed.message : null);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (write.isPending) return;
    if (!name.trim()) return setTyped({ field: "name", message: "Give the card a name" });
    if (last4.trim() !== "" && !/^\d{4}$/.test(last4.trim())) return setTyped({ field: "last4", message: "Type the last 4 digits, like 1234" });
    const sDay = dayOf(statementDay);
    if (sDay === "bad") return setTyped({ field: "statement", message: "The day must be between 1 and 31" });
    const dDay = dayOf(dueDay);
    if (dDay === "bad") return setTyped({ field: "due", message: "The day must be between 1 and 31" });
    setTyped(null);
    const body: CardBody = {
      card_name: name.trim(),
      card_bank: bank.trim(),
      card_primary_color: fromHex(primary),
      card_secondary_color: fromHex(secondary),
      last_4_digits: last4.trim() || null,
      statement_day: sDay,
      due_day: dDay,
      // Rupees as typed: the server turns them into paise (`validate::paise_from_text`) and says
      // what is wrong with them. Left blank, the card keeps its limit.
      ...(limit.trim() ? { credit_limit: limit.trim() } : {}),
      // "Not set" leaves the card's account (and its payments') as they are.
      ...(payFrom ? { pay_from_account_id: payFrom } : {}),
    };
    if (card) body.card_id = card.card_id;
    write.submit(body, onDone);
  };

  const title = card ? `Edit ${card.card_name}` : "Add a card";
  return (
    <Panel as="div" className="surface-enter">
      <form
        aria-label={title}
        onSubmit={submit}
        onChange={() => {
          setTyped(null);
          if (write.error) write.reset();
        }}
        noValidate
        className="flex flex-col gap-4"
      >
        <Labelled id={`${ids}-name`} label="Name" error={errorFor("name")}>
          {(p) => <Input {...p} value={name} maxLength={100} placeholder="Everyday card" onChange={(e) => setName(e.target.value)} />}
        </Labelled>
        <Labelled id={`${ids}-bank`} label="Bank">
          {(p) => <Input {...p} value={bank} maxLength={100} placeholder="Example Bank" onChange={(e) => setBank(e.target.value)} />}
        </Labelled>
        <Labelled id={`${ids}-last4`} label="Last 4 digits" error={errorFor("last4")}>
          {(p) => <Input {...p} inputMode="numeric" autoComplete="off" maxLength={4} value={last4} placeholder="1234" onChange={(e) => setLast4(e.target.value)} />}
        </Labelled>
        <div className="grid grid-cols-2 gap-3">
          <Labelled id={`${ids}-statement`} label="Statement day" error={errorFor("statement")}>
            {(p) => <Input {...p} inputMode="numeric" autoComplete="off" value={statementDay} placeholder="1 to 31" onChange={(e) => setStatementDay(e.target.value)} />}
          </Labelled>
          <Labelled id={`${ids}-due`} label="Due day" error={errorFor("due")}>
            {(p) => <Input {...p} inputMode="numeric" autoComplete="off" value={dueDay} placeholder="1 to 31" onChange={(e) => setDueDay(e.target.value)} />}
          </Labelled>
        </div>
        <Labelled id={`${ids}-limit`} label="Credit limit (₹)" error={errorFor("limit")}>
          {(p) => <MoneyInput {...p} value={limit} onChange={(e) => setLimit(e.target.value)} className="font-mono" />}
        </Labelled>
        <Labelled id={`${ids}-pay`} label="Pay the bill from">
          {(p) => (
            <Select {...p} value={payFrom} onChange={(e) => setPayFrom(e.target.value)}>
              <option value="">Not set</option>
              {(accounts.data ?? []).map((a) => (
                <option key={a.account_id} value={a.account_id}>
                  {a.name}
                </option>
              ))}
            </Select>
          )}
        </Labelled>
        <div className="grid grid-cols-2 gap-3">
          <Labelled id={`${ids}-primary`} label="Card colour">
            {(p) => <input {...p} type="color" value={primary} onChange={(e) => setPrimary(e.target.value)} className="h-11 w-full cursor-pointer rounded-md border border-separator bg-transparent p-1" />}
          </Labelled>
          <Labelled id={`${ids}-secondary`} label="Text colour">
            {(p) => <input {...p} type="color" value={secondary} onChange={(e) => setSecondary(e.target.value)} className="h-11 w-full cursor-pointer rounded-md border border-separator bg-transparent p-1" />}
          </Labelled>
        </div>
        {write.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {write.error.message}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          <button type="submit" className={cn(pillClass, buttonPad())} disabled={write.isPending}>
            {write.isPending ? "Saving…" : card ? "Save" : "Add card"}
          </button>
          <SaveAnyway write={write} />
          <button type="button" className={cn(pillClass, buttonPad())} onClick={onDone}>
            Cancel
          </button>
        </div>
      </form>
    </Panel>
  );
}
