import { useState } from "react";

import { Sheet } from "@/components/ui/sheet";
import { Button } from "@/components/ui/button";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import { OtherActions } from "@/components/ui/unsaved";
import { useTyped } from "@/hooks/useTyped";
import type { IncomeOut } from "@/services/generated";
import { paiseToInput } from "@/utils/money";
import { useAccounts } from "../api";
import { SaveAnyway } from "../SaveAnyway";
import { useCreateIncome, useDeleteIncome, useUpdateIncome, type IncomeBody } from "./api";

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


export function IncomeSheet({ income, onDone }: { income?: IncomeOut; onDone: () => void }) {
  const { data: accounts = [] } = useAccounts();
  const create = useCreateIncome();
  const update = useUpdateIncome();
  const remove = useDeleteIncome();
  const write = income ? update : create;
  const name = income ? `Edit ${income.label}` : "Add income";
  const initial = income ? { label: income.label, amount: paiseToInput(income.amount_paise), day: String(income.day_of_month), account: income.account_id ?? "" } : blank;
  const [f, setF] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  const id = name.replace(/\W+/g, "-").toLowerCase();
  const { typed, watch } = useTyped();
  const saved = () => {
    toast.success("Saved");
    onDone();
  };
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const body = check(f);
    if (typeof body === "string") return setError(body);
    setError(null);
    if (income) update.submit({ ...body, income_id: income.income_id }, saved);
    else create.submit(body, saved);
  };
  return (
    <Sheet title={name} onClose={onDone}>
    <form {...watch} onSubmit={submit} noValidate aria-label={name} className="flex flex-col gap-3">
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
        <Button type="submit" variant="solid" disabled={write.isPending}>
          {income ? "Save" : "Add income"}
        </Button>
      </div>
    </form>
    {income && (
      <OtherActions waiting={typed}>
        <ConfirmButton disabled={remove.isPending} confirmLabel={`Tap again to remove ${income.label}`} onConfirm={() => remove.submit({ id: income.income_id }, () => {
          toast.success(`${income.label} removed`);
          onDone();
        })}>
          Remove<span className="sr-only"> {income.label}</span>
        </ConfirmButton>
        {remove.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{remove.error.message}</p>}
      </OtherActions>
    )}
    </Sheet>
  );
}
