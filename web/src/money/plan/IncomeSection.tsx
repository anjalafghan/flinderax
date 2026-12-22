import { useState } from "react";

import { AskForm } from "@/components/ui/ask-form";
import { Button } from "@/components/ui/button";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { AccountOut, IncomeOut } from "@/services/generated";
import { paiseToInput } from "@/utils/money";
import { useAccounts } from "../api";
import { inr } from "../format";
import { SaveAnyway } from "../SaveAnyway";
import { useCreateIncome, useDeleteIncome, useIncomes, useUpdateIncome, type IncomeBody } from "./api";

const ordinal = (n: number) => {
  const s = n % 100 >= 11 && n % 100 <= 13 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th");
  return `${n}${s}`;
};

interface Fields {
  label: string;
  amount: string;
  day: string;
  account: string;
}

const blank: Fields = { label: "", amount: "", day: "", account: "" };

/** The typed fields as the server's body, or what is wrong with them. */
function check(f: Fields): IncomeBody | string {
  const day = Number(f.day.trim());
  if (!f.label.trim()) return "Give it a name.";
  // The amount goes as typed: the server reads the rupees.
  if (!f.amount.trim()) return "Type an amount above ₹0.";
  if (!/^\d{1,2}$/.test(f.day.trim()) || day < 1 || day > 31) return "The day is a day of the month, 1 to 31.";
  return { label: f.label.trim(), amount: f.amount.trim(), day_of_month: day, account_id: f.account || null };
}

function IncomeForm({
  name,
  initial,
  accounts,
  submitLabel,
  write,
  onSubmit,
  onCancel,
}: {
  name: string;
  initial: Fields;
  accounts: AccountOut[];
  submitLabel: string;
  write: ReturnType<typeof useCreateIncome> | ReturnType<typeof useUpdateIncome>;
  onSubmit: (body: IncomeBody) => void;
  onCancel?: () => void;
}) {
  const [f, setF] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  const id = name.replace(/\W+/g, "-").toLowerCase();
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const body = check(f);
    if (typeof body === "string") return setError(body);
    setError(null);
    onSubmit(body);
  };
  return (
    <form onSubmit={submit} noValidate aria-label={name} className="flex flex-col gap-3">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`${id}-label`}>Name</Label>
        <Input id={`${id}-label`} value={f.label} onChange={(e) => setF({ ...f, label: e.target.value })} placeholder="Salary" />
      </div>
      <div className="grid grid-cols-2 gap-3">
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor={`${id}-amount`}>Amount</Label>
          <MoneyInput id={`${id}-amount`} value={f.amount} onChange={(e) => setF({ ...f, amount: e.target.value })} />
        </div>
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor={`${id}-day`}>Day of month</Label>
          <Input id={`${id}-day`} inputMode="numeric" maxLength={2} value={f.day} onChange={(e) => setF({ ...f, day: e.target.value })} placeholder="30" />
        </div>
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`${id}-account`}>Paid into</Label>
        <Select id={`${id}-account`} value={f.account} onChange={(e) => setF({ ...f, account: e.target.value })}>
          <option value="">No account</option>
          {accounts.map((a) => (
            <option key={a.account_id} value={a.account_id}>
              {a.name}
            </option>
          ))}
        </Select>
      </div>
      {(error ?? write.error?.message) && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error ?? write.error?.message}
        </p>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        <SaveAnyway write={write} />
        {onCancel && (
          <Button type="button" variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
        )}
        <Button type="submit" disabled={write.isPending}>
          {submitLabel}
        </Button>
      </div>
    </form>
  );
}

function IncomeRow({ income, accounts }: { income: IncomeOut; accounts: AccountOut[] }) {
  const [editing, setEditing] = useState(false);
  const update = useUpdateIncome();
  const remove = useDeleteIncome();
  const into = accounts.find((a) => a.account_id === income.account_id)?.name;
  if (editing) {
    return (
      <li className="py-3">
        <IncomeForm
          name={`Edit ${income.label}`}
          initial={{ label: income.label, amount: paiseToInput(income.amount_paise), day: String(income.day_of_month), account: income.account_id ?? "" }}
          accounts={accounts}
          submitLabel="Save"
          write={update}
          onSubmit={(body) => update.submit({ ...body, income_id: income.income_id }, () => setEditing(false))}
          onCancel={() => setEditing(false)}
        />
      </li>
    );
  }
  return (
    <li className="flex flex-col gap-2 py-3">
      <div className="min-w-0">
        <p className="m-0 truncate text-body-md font-medium text-foreground">{income.label}</p>
        <p className="m-0 text-body-sm text-muted-foreground">
          <span className="font-mono tabular-nums">{inr(income.amount_paise)}</span> on the {ordinal(income.day_of_month)}
          {into ? `, into ${into}` : ""}
        </p>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button variant="secondary" aria-label={`Edit ${income.label}`} onClick={() => setEditing(true)}>
          Edit
        </Button>
        <ConfirmButton
         
          disabled={remove.isPending}
          confirmLabel={
            <>
              Tap again to remove<span className="sr-only"> {income.label}</span>
            </>
          }
          onConfirm={() => remove.submit({ id: income.income_id })}
        >
          Remove<span className="sr-only"> {income.label}</span>
        </ConfirmButton>
      </div>
      {remove.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {remove.error.message}
        </p>
      )}
    </li>
  );
}

/** Income (old `PlanPage.tsx` IncomeSection): your paydays set the pay period. */
export function IncomeSection() {
  const { data: incomes } = useIncomes();
  const { data: accounts = [] } = useAccounts();
  const create = useCreateIncome();
  return (
    <section aria-labelledby="income-h" className="flex flex-col gap-3">
      <SectionHead id="income-h" title="Income" />
      <Panel as="div" className="flex flex-col gap-4">
        <p className="m-0 text-body-sm text-muted-foreground">Your next payday sets the "until" date for what is left to spend.</p>
        {incomes && incomes.length === 0 && <p className="m-0 text-body-md text-muted-foreground">No income yet. Add your salary.</p>}
        {incomes && incomes.length > 0 && (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {incomes.map((i) => (
              <IncomeRow key={i.income_id} income={i} accounts={accounts} />
            ))}
          </ul>
        )}
        <div className="border-t border-separator pt-4">
          <AskForm label="Add income">
            {(close) => (
              <IncomeForm name="Add income" initial={blank} accounts={accounts} submitLabel="Add income" write={create} onSubmit={(body) => create.submit(body, close)} />
            )}
          </AskForm>
        </div>
      </Panel>
    </section>
  );
}
