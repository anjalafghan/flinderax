import { useState, type FormEvent } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select } from "@/components/ui/select";
import { Sheet } from "@/components/ui/sheet";
import { toast } from "@/components/ui/toast";
import { OtherActions } from "@/components/ui/unsaved";
import { useTyped } from "@/hooks/useTyped";
import type { AccountOut } from "@/services/generated";
import { moneyKeys, useWrite } from "../api";
import { BalanceForm } from "../EarmarkBar";
import { inr } from "../format";
import { CategoryOptions } from "../transactions/CategoryOptions";
import { accountDetails } from "./accountWords";

/** What a wallet's texts call it and what its payments are, as the server takes them. */
interface Filing {
  text_names: string;
  default_category: string;
}

export function FilingFields({ id, f, set }: { id: string; f: Filing; set: (f: Filing) => void }) {
  return (
    <>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`${id}-names`}>Its texts call it</Label>
        <Input id={`${id}-names`} value={f.text_names} onChange={(e) => set({ ...f, text_names: e.target.value })} placeholder="RWallet, IRCTC eWallet" />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`${id}-category`}>Its payments are</Label>
        <Select id={`${id}-category`} value={f.default_category} onChange={(e) => set({ ...f, default_category: e.target.value })}>
          <option value="">As each one reads</option>
          <CategoryOptions />
        </Select>
      </div>
    </>
  );
}

const useUpdateAccount = () =>
  useWrite<{ account_id: string; text_names: string | null; default_category: string | null }>("/api/account/update", [moneyKeys.accounts]);

function FilingForm({ a, onDone }: { a: AccountOut; onDone: () => void }) {
  const [f, setF] = useState<Filing>({ text_names: a.text_names ?? "", default_category: a.default_category ?? "" });
  const update = useUpdateAccount();
  const save = (e: FormEvent) => {
    e.preventDefault();
    if (update.isPending) return;
    update.submit({ account_id: a.account_id, text_names: f.text_names.trim() || null, default_category: f.default_category || null }, () => {
      toast.success("Saved");
      onDone();
    });
  };
  return (
    <form onSubmit={save} noValidate aria-label={`Edit ${a.name}`} className="flex w-full flex-col gap-3">
      <FilingFields id={`edit-${a.account_id}`} f={f} set={setF} />
      {update.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {update.error.message}
        </p>
      )}
      <div className="flex justify-end">
        <Button type="submit" variant="solid" disabled={update.isPending}>
          Save
        </Button>
      </div>
    </form>
  );
}

/** One account: its balance now, what it is, and what it is called and used for. */
export function AccountSheet({ account, onDone }: { account: AccountOut; onDone: () => void }) {
  // Each form closes the sheet when it saves, so one waits while the other holds typed text.
  const balance = useTyped();
  const filing = useTyped();
  return (
    <Sheet title={account.name} onClose={onDone}>
      <p className="m-0 break-words text-body-sm text-muted-foreground">
        {accountDetails(account)}
        {typeof account.balance_paise === "number" && ` · ${inr(account.balance_paise)} now`}
      </p>
      <fieldset disabled={filing.typed} className="min-w-0 border-0 p-0" {...balance.watch}>
        <BalanceForm accountId={account.account_id} name={account.name} inSheet onDone={onDone} />
      </fieldset>
      <OtherActions waiting={balance.typed}>
        <div className="w-full" {...filing.watch}>
          <FilingForm a={account} onDone={onDone} />
        </div>
      </OtherActions>
    </Sheet>
  );
}
