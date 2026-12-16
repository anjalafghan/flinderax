import { useState, type FormEvent } from "react";
import { useNavigate } from "react-router-dom";

import { Input } from "@/components/ui/input";
import { Panel, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { CardDetail, CardId, CardPayload } from "@/services/generated";
import { paiseToInput } from "@/utils/money";
import { moneyKeys, useAccounts, useWrite } from "../api";

const fieldClass = "flex min-w-0 flex-col gap-1 text-label-sm text-muted-foreground";

const useSaveCard = (path: "create" | "update") =>
  useWrite<CardPayload, CardId>(path === "create" ? "/api/card/create" : "/api/card/update", [moneyKeys.cards]);
const useDeleteCard = () => useWrite<{ card_id: string }, CardId>("/api/card/delete", [moneyKeys.cards]);

type Draft = { name: string; bank: string; last4: string; statement: string; due: string; limit: string; payFrom: string };

const dayOf = (text: string) => (text.trim() === "" ? undefined : Number(text));

/** The card as the server takes it: the limit as typed (the server reads the rupees), blanks left out. */
function payload(d: Draft, colours: Pick<CardPayload, "card_primary_color" | "card_secondary_color">): CardPayload {
  const body: CardPayload = { card_name: d.name.trim(), card_bank: d.bank.trim(), ...colours };
  if (d.last4.trim()) body.last_4_digits = d.last4.trim();
  const statement = dayOf(d.statement);
  const due = dayOf(d.due);
  if (statement !== undefined) body.statement_day = statement;
  if (due !== undefined) body.due_day = due;
  if (d.limit.trim()) body.credit_limit = d.limit.trim();
  if (d.payFrom) body.pay_from_account_id = d.payFrom;
  return body;
}

/** The fields: name, bank, last four digits, statement and due days, credit limit and the account it is paid from. */
function Fields({ d, set }: { d: Draft; set: (d: Draft) => void }) {
  const accounts = useAccounts();
  const banks = (accounts.data ?? []).filter((a) => a.kind === "bank");
  const field = (key: keyof Draft) => ({ value: d[key], onChange: (e: { target: { value: string } }) => set({ ...d, [key]: e.target.value }) });
  return (
    <div className="grid gap-3 sm:grid-cols-2 md:grid-cols-3">
      <label className={fieldClass}>
        Name
        <Input maxLength={80} {...field("name")} />
      </label>
      <label className={fieldClass}>
        Bank
        <Input maxLength={80} {...field("bank")} />
      </label>
      <label className={fieldClass}>
        Last 4 digits
        <Input inputMode="numeric" maxLength={4} autoComplete="off" {...field("last4")} />
      </label>
      <label className={fieldClass}>
        Statement day
        <Input type="number" min={1} max={31} {...field("statement")} />
      </label>
      <label className={fieldClass}>
        Due day
        <Input type="number" min={1} max={31} {...field("due")} />
      </label>
      <label className={fieldClass}>
        Credit limit (₹)
        <Input inputMode="decimal" autoComplete="off" className="font-mono tabular-nums" {...field("limit")} />
      </label>
      <label className={fieldClass}>
        Paid from
        <Select {...field("payFrom")}>
          <option value="">Not set</option>
          {banks.map((a) => (
            <option key={a.account_id} value={a.account_id}>
              {a.name}
            </option>
          ))}
        </Select>
      </label>
    </div>
  );
}

function Failed({ error }: { error: Error | null }) {
  return error ? (
    <p role="alert" className="m-0 text-body-sm text-accent-red">
      {error.message}
    </p>
  ) : null;
}

/**
 * A card's settings on its page (restore A30): name, bank, last four digits, statement and due days,
 * credit limit and the account that pays it; and Delete card, which asks first and goes back to the
 * cards. The server checks every field again and its refusal is shown as it is.
 */
export function CardSettings({ card }: { card: CardDetail }) {
  const navigate = useNavigate();
  const save = useSaveCard("update");
  const remove = useDeleteCard();
  const [open, setOpen] = useState(false);
  const [asking, setAsking] = useState(false);
  const start = (): Draft => ({
    name: card.card_name,
    bank: card.card_bank,
    last4: card.last_4_digits ?? "",
    statement: card.statement_day?.toString() ?? "",
    due: card.due_day?.toString() ?? "",
    limit: card.credit_limit_paise == null ? "" : paiseToInput(card.credit_limit_paise),
    payFrom: card.pay_from_account_id ?? "",
  });
  const [d, set] = useState(start);
  if (!open)
    return (
      <div>
        <button type="button" className={pillClass} onClick={() => (set(start()), setOpen(true))}>
          Card settings
        </button>
      </div>
    );
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const body = payload(d, { card_primary_color: card.card_primary_color, card_secondary_color: card.card_secondary_color });
    save.submit({ card_id: card.card_id, ...body }, () => setOpen(false));
  };
  return (
    <Panel as="div" className="surface-enter">
      <form aria-label="Card settings" onSubmit={submit} className="flex flex-col gap-4">
        <Fields d={d} set={set} />
        <Failed error={save.error ?? remove.error} />
        <div className="flex flex-wrap gap-2">
          <button type="submit" className={pillClass} disabled={save.isPending || !d.name.trim()}>
            Save
          </button>
          <button type="button" className={pillClass} onClick={() => setOpen(false)}>
            Cancel
          </button>
          {!asking && (
            <button type="button" className={`${pillClass} ml-auto`} onClick={() => setAsking(true)}>
              Delete card
            </button>
          )}
        </div>
        {asking && (
          <div role="group" aria-label="Delete this card" className="surface-enter flex flex-wrap items-center gap-2">
            <p className="m-0 text-body-sm text-foreground">Delete {card.card_name}? Its figures, EMIs and pending charges go too. Payments it pays must be ended or moved first, and its bill paid.</p>
            <button
              type="button"
              className={pillClass}
              disabled={remove.isPending}
              onClick={() => remove.submit({ card_id: card.card_id }, () => navigate("/money/cards", { replace: true }))}
            >
              Yes, delete it
            </button>
            <button type="button" className={pillClass} onClick={() => setAsking(false)}>
              Keep it
            </button>
          </div>
        )}
      </form>
    </Panel>
  );
}

const EMPTY: Draft = { name: "", bank: "", last4: "", statement: "", due: "", limit: "", payFrom: "" };

/** "Add a card" on the Cards page (restore A30). */
export function AddCard() {
  const create = useSaveCard("create");
  const [open, setOpen] = useState(false);
  const [d, set] = useState(EMPTY);
  if (!open)
    return (
      <div>
        <button type="button" className={pillClass} onClick={() => (set(EMPTY), setOpen(true))}>
          Add a card
        </button>
      </div>
    );
  const ready = d.name.trim() !== "" && d.bank.trim() !== "" && !create.isPending;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!ready) return;
    create.submit(payload(d, { card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255] }), () => setOpen(false));
  };
  return (
    <Panel as="div" className="surface-enter">
      <form aria-label="Add a card" onSubmit={submit} className="flex flex-col gap-4">
        <Fields d={d} set={set} />
        <Failed error={create.error} />
        <div className="flex flex-wrap gap-2">
          <button type="submit" className={pillClass} disabled={!ready}>
            Add
          </button>
          <button type="button" className={pillClass} onClick={() => setOpen(false)}>
            Cancel
          </button>
        </div>
      </form>
    </Panel>
  );
}
