import { useId, useState, type FormEvent, type ReactNode } from "react";

import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, pillClass } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import { Select } from "@/components/ui/select";
import { ApiError } from "@/services/api";
import type { CommitmentOut } from "@/services/generated";
import { cn } from "@/utils/cn";
import { paiseToInput, toPaise } from "@/utils/money";
import { useAccounts, useCards } from "../api";
import { CATEGORIES } from "../transactions/categories";
import { todayIst } from "../transactions/api";
import { useCreateCommitment, useUpdateCommitment, type CommitmentBody } from "./api";
import { errorField, MONTHS, type Field } from "./words";

/** The input a refusal names: the `field` of its body. */
const fieldOf = (e: ApiError): string | null => {
  const f = (e.data as { field?: unknown } | null)?.field;
  return typeof f === "string" ? f : null;
};

type Cadence = "monthly" | "every" | "yearly";

const CADENCES: { value: Cadence; label: string }[] = [
  { value: "monthly", label: "Every month" },
  { value: "every", label: "Every few months" },
  { value: "yearly", label: "Once a year" },
];

const fieldClass = "flex min-w-0 flex-col gap-1 text-label-sm text-muted-foreground";
const tall = "min-h-11";

/** "Want or need": empty takes the category's. Card EMIs are on the savings side. */
const BUCKETS: { value: string; label: string }[] = [
  { value: "", label: "As its category says" },
  { value: "needs", label: "Need" },
  { value: "wants", label: "Want" },
  { value: "savings", label: "Savings (an EMI, a SIP)" },
];

/** The "Paid by" choice: an account's id, or `card:<id>`. */
const CARD = "card:";
const payerOf = (c?: CommitmentOut) => (c?.card_id ? `${CARD}${c.card_id}` : (c?.account_id ?? ""));

const cadenceOf = (c: CommitmentOut): Cadence => (c.frequency === "yearly" ? "yearly" : c.every_months > 1 ? "every" : "monthly");

/**
 * Add or edit one fixed payment. One column on a phone. The amount is typed in rupees and sent as
 * paise (`toPaise`); a refusal from the server is shown beside the field it is about. `onDone` runs
 * once the save has landed (the plan and the list are refreshed by then).
 */
export function PaymentForm({ payment, onDone }: { payment?: CommitmentOut; onDone: () => void }) {
  const accounts = useAccounts();
  const cards = useCards();
  const create = useCreateCommitment();
  const update = useUpdateCommitment();
  const write = payment ? update : create;
  const ids = useId();

  const [label, setLabel] = useState(payment?.label ?? "");
  const [amount, setAmount] = useState(payment ? paiseToInput(payment.amount_paise) : "");
  const [day, setDay] = useState(payment ? String(payment.day_of_month) : "");
  const [cadence, setCadence] = useState<Cadence>(payment ? cadenceOf(payment) : "monthly");
  const [every, setEvery] = useState(payment && payment.every_months > 1 ? payment.every_months : 3);
  const [first, setFirst] = useState(payment?.first_month ?? todayIst().slice(0, 7));
  const [dueMonth, setDueMonth] = useState(payment?.due_month ? String(payment.due_month) : "");
  const [category, setCategory] = useState(payment?.category ?? "bills");
  const [payer, setPayer] = useState(payerOf(payment));
  const [bucket, setBucket] = useState(payment?.bucket ?? "");
  const [toAccount, setToAccount] = useState(payment?.to_account_id ?? "");
  const [startMonth, setStartMonth] = useState(payment?.start_month ?? "");
  const [endMonth, setEndMonth] = useState(payment?.end_month ?? "");
  const [pausedUntil, setPausedUntil] = useState(payment?.paused_until ?? "");
  const [spread, setSpread] = useState(payment?.spread ?? false);
  const [paused, setPaused] = useState(payment ? !payment.active : false);
  // What is wrong with the typing, found before anything is sent: the input and its words.
  const [typed, setTyped] = useState<{ field: Field; message: string } | null>(null);

  // The server's refusal, placed beside its field (422), else under the form.
  const refused = write.error ? (write.error instanceof ApiError && write.error.status === 422 ? errorField(write.error.message, fieldOf(write.error)) : { field: null, message: write.error.message }) : null;
  const errorFor = (f: Field) => (typed?.field === f ? typed.message : refused?.field === f ? refused.message : null);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (write.isPending) return;
    const paise = toPaise(amount);
    if (paise === null) return setTyped({ field: "amount", message: "Type the amount in rupees, like 1,499 or 1,499.50" });
    const dayText = day.trim();
    if (!/^\d{1,2}$/.test(dayText) || Number(dayText) < 1 || Number(dayText) > 31) return setTyped({ field: "day", message: "The day must be between 1 and 31" });
    setTyped(null);
    const body: CommitmentBody = {
      label: label.trim(),
      amount_paise: paise,
      day_of_month: Number(dayText),
      // Paid by a card: the server takes the card's pay-from account.
      account_id: payer && !payer.startsWith(CARD) ? payer : null,
      card_id: payer.startsWith(CARD) ? payer.slice(CARD.length) : "",
      to_account_id: toAccount || null,
      category,
      frequency: cadence === "yearly" ? "yearly" : "monthly",
      due_month: cadence === "yearly" && dueMonth ? Number(dueMonth) : null,
      every_months: cadence === "every" ? every : 1,
      first_month: cadence === "every" ? first : null,
      active: !paused,
      spread: cadence === "monthly" && spread,
      start_month: startMonth || null,
      end_month: endMonth || null,
      // Empty clears a pause.
      paused_until: pausedUntil,
    };
    if (bucket) body.bucket = bucket;
    if (payment) body.commitment_id = payment.commitment_id;
    write.submit(body, onDone);
  };

  const name = payment ? `Edit ${payment.label}` : "Add a fixed payment";
  return (
    <Panel as="div" className="surface-enter">
      <form
        aria-label={name}
        onSubmit={submit}
        // Changing anything clears the last refusal: it was about what was typed before.
        onChange={() => {
          setTyped(null);
          if (write.error) write.reset();
        }}
        noValidate
        className="flex flex-col gap-4"
      >
        <Labelled id={`${ids}-label`} label="Name" error={errorFor("label")}>
          {(p) => <Input {...p} value={label} maxLength={100} placeholder="Rent, phone bill" onChange={(e) => setLabel(e.target.value)} />}
        </Labelled>
        <Labelled id={`${ids}-amount`} label="Amount (₹)" error={errorFor("amount")}>
          {(p) => <MoneyInput {...p} value={amount} onChange={(e) => setAmount(e.target.value)} className="font-mono" />}
        </Labelled>
        <Labelled id={`${ids}-day`} label="Day of the month" error={errorFor("day")}>
          {(p) => <Input {...p} inputMode="numeric" autoComplete="off" value={day} placeholder="1 to 31" onChange={(e) => setDay(e.target.value)} />}
        </Labelled>

        <div role="group" aria-label="How often" className={cn(segBarClass, "grid w-full grid-cols-3 self-stretch")}>
          {CADENCES.map((c) => (
            <button
              key={c.value}
              type="button"
              aria-pressed={cadence === c.value}
              className={cn(segItemClass(cadence === c.value), tall, "justify-center whitespace-normal px-2 text-center")}
              onClick={() => {
                setCadence(c.value);
                // Only a monthly payment can be paid by a card (S6-T11).
                if (c.value !== "monthly" && payer.startsWith(CARD)) setPayer("");
              }}
            >
              {c.label}
            </button>
          ))}
        </div>
        {cadence === "every" && (
          <>
            <Labelled id={`${ids}-every`} label="Every how many months" error={errorFor("every")}>
              {(p) => (
                <Select {...p} value={every} onChange={(e) => setEvery(Number(e.target.value))}>
                  {Array.from({ length: 10 }, (_, i) => i + 2).map((n) => (
                    <option key={n} value={n}>
                      Every {n} months
                    </option>
                  ))}
                </Select>
              )}
            </Labelled>
            <Labelled id={`${ids}-first`} label="First due" error={errorFor("first")}>
              {(p) => <Input {...p} type="month" value={first} onChange={(e) => setFirst(e.target.value)} />}
            </Labelled>
          </>
        )}
        {cadence === "yearly" && (
          <Labelled id={`${ids}-due`} label="Month it's due" error={errorFor("due")}>
            {(p) => (
              <Select {...p} value={dueMonth} onChange={(e) => setDueMonth(e.target.value)}>
                <option value="">Not sure yet</option>
                {MONTHS.map((m, i) => (
                  <option key={m} value={i + 1}>
                    {m}
                  </option>
                ))}
              </Select>
            )}
          </Labelled>
        )}

        <Labelled id={`${ids}-category`} label="Category" error={errorFor("category")}>
          {(p) => (
            <Select
              {...p}
              value={category}
              onChange={(e) => {
                setCategory(e.target.value);
                // A new category takes its own want or need unless one is picked again.
                setBucket("");
              }}
            >
              {CATEGORIES.map((c) => (
                <option key={c.value} value={c.value}>
                  {c.label}
                </option>
              ))}
            </Select>
          )}
        </Labelled>
        <Labelled id={`${ids}-bucket`} label="Want or need" error={null}>
          {(p) => (
            <Select {...p} value={bucket} onChange={(e) => setBucket(e.target.value)}>
              {BUCKETS.map((b) => (
                <option key={b.value} value={b.value}>
                  {b.label}
                </option>
              ))}
            </Select>
          )}
        </Labelled>
        <Labelled id={`${ids}-account`} label="Paid by" error={errorFor("account")}>
          {(p) => (
            <Select {...p} value={payer} onChange={(e) => setPayer(e.target.value)}>
              <option value="">Not set</option>
              <optgroup label="Accounts">
                {(accounts.data ?? []).map((a) => (
                  <option key={a.account_id} value={a.account_id}>
                    {a.name}
                  </option>
                ))}
              </optgroup>
              {cadence === "monthly" && (cards.data?.cards ?? []).length > 0 && (
                <optgroup label="Cards">
                  {(cards.data?.cards ?? []).map((c) => (
                    <option key={c.card_id} value={`${CARD}${c.card_id}`}>
                      {c.card_name}
                    </option>
                  ))}
                </optgroup>
              )}
            </Select>
          )}
        </Labelled>
        {cadence !== "monthly" && (cards.data?.cards ?? []).length > 0 && <p className="m-0 text-body-sm text-muted-foreground">Only monthly payments can be paid by a card for now.</p>}
        <Labelled id={`${ids}-to`} label="Goes to account" error={null}>
          {(p) => (
            <Select {...p} value={toAccount} onChange={(e) => setToAccount(e.target.value)}>
              <option value="">Not set</option>
              {(accounts.data ?? []).map((a) => (
                <option key={a.account_id} value={a.account_id}>
                  {a.name}
                </option>
              ))}
            </Select>
          )}
        </Labelled>
        <Labelled id={`${ids}-start`} label="Starts" error={null}>
          {(p) => <Input {...p} type="month" value={startMonth} onChange={(e) => setStartMonth(e.target.value)} />}
        </Labelled>
        <Labelled id={`${ids}-end`} label="Ends after" error={null}>
          {(p) => <Input {...p} type="month" value={endMonth} onChange={(e) => setEndMonth(e.target.value)} />}
        </Labelled>
        <Labelled id={`${ids}-pause`} label="Pause until" error={errorFor("pause")}>
          {(p) => <Input {...p} type="month" value={pausedUntil} onChange={(e) => setPausedUntil(e.target.value)} />}
        </Labelled>

        {cadence === "monthly" && (
          <Check id={`${ids}-spread`} checked={spread} onChange={setSpread} label="Paid in bits through the month" error={errorFor("spread")}>
            Small payments of its category through the month pay it down, like daily autopays or travel fares.
          </Check>
        )}
        {payment && (
          <Check id={`${ids}-paused`} checked={paused} onChange={setPaused} label="Paused">
            Nothing is kept for it while it is paused.
          </Check>
        )}

        {refused && refused.field === null && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {refused.message}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          <button type="submit" className={cn(pillClass, tall, "px-5")} disabled={write.isPending}>
            {write.isPending ? "Saving…" : payment ? "Save" : "Add"}
          </button>
          <button type="button" className={cn(pillClass, tall, "px-5")} onClick={onDone}>
            Cancel
          </button>
        </div>
      </form>
    </Panel>
  );
}

type FieldProps = { id: string; "aria-invalid"?: boolean; "aria-describedby"?: string };

/** A label over its input, and the refusal about it under it (tied by `aria-describedby`). */
function Labelled({ id, label, error, children }: { id: string; label: string; error: string | null; children: (p: FieldProps) => ReactNode }) {
  const errorId = `${id}-error`;
  return (
    <div className={fieldClass}>
      <label htmlFor={id}>{label}</label>
      {children({ id, ...(error ? { "aria-invalid": true, "aria-describedby": errorId } : {}) })}
      {error && (
        <p id={errorId} role="alert" className="m-0 text-body-sm text-accent-red">
          {error}
        </p>
      )}
    </div>
  );
}

function Check({
  id,
  checked,
  onChange,
  label,
  error,
  children,
}: {
  id: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  error?: string | null;
  children: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className="flex min-h-11 items-center gap-3 text-body-md text-foreground">
        <input
          id={id}
          type="checkbox"
          aria-describedby={`${id}-note`}
          className="h-5 w-5 shrink-0 accent-foreground"
          checked={checked}
          onChange={(e) => onChange(e.target.checked)}
        />
        {label}
      </label>
      <p id={`${id}-note`} className="m-0 pl-8 text-body-sm text-muted-foreground">
        {children}
      </p>
      {error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error}
        </p>
      )}
    </div>
  );
}
