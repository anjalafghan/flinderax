import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Panel, SectionHead } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { AccountOut } from "@/services/generated";
import { moneyKeys, useAccounts, useWrite } from "../api";
import { inr } from "../format";
import { CATEGORIES, categoryLabel } from "../transactions/categories";

const KINDS = [
  { value: "bank", label: "Bank account" },
  { value: "wallet", label: "Wallet" },
  { value: "cash", label: "Cash" },
  { value: "fd", label: "Fixed deposit" },
  { value: "rd", label: "Recurring deposit" },
] as const;

const ROLES = [
  { value: "spending", label: "Spending" },
  { value: "reserve", label: "Savings (reserve)" },
  { value: "other", label: "Neither" },
] as const;

const kindLabel = (kind: string) => KINDS.find((k) => k.value === kind)?.label ?? kind;

/** What a wallet's texts call it and what its payments are, as the server takes them. */
interface Filing {
  text_names: string;
  default_category: string;
}

function FilingFields({ id, f, set }: { id: string; f: Filing; set: (f: Filing) => void }) {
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
          {CATEGORIES.map((c) => (
            <option key={c.value} value={c.value}>
              {c.label}
            </option>
          ))}
        </Select>
      </div>
    </>
  );
}

const useCreateAccount = () => useWrite<Record<string, string>, { account_id: string }>("/api/account/create", [moneyKeys.accounts]);
const useUpdateAccount = () =>
  useWrite<{ account_id: string; text_names: string | null; default_category: string | null }>("/api/account/update", [moneyKeys.accounts]);

const blank = { name: "", kind: "bank", role: "spending", last4: "", text_names: "", default_category: "" };

function AddAccount() {
  const [f, setF] = useState(blank);
  const [error, setError] = useState<string | null>(null);
  const create = useCreateAccount();
  const wallet = f.kind === "wallet";
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!f.name.trim()) return setError("Give it a name.");
    setError(null);
    const body: Record<string, string> = { name: f.name.trim(), kind: f.kind, role: f.kind === "bank" ? f.role : "other" };
    if (f.kind === "bank" && f.last4.trim()) body.last_4_digits = f.last4.trim();
    if (wallet && f.text_names.trim()) body.text_names = f.text_names.trim();
    if (wallet && f.default_category) body.default_category = f.default_category;
    create.submit(body, () => setF(blank));
  };
  return (
    <form onSubmit={submit} noValidate aria-label="Add account" className="flex flex-col gap-3">
      <div className="grid grid-cols-2 gap-3">
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="add-account-name">Name</Label>
          <Input id="add-account-name" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder="HDFC" />
        </div>
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="add-account-kind">Kind</Label>
          <Select id="add-account-kind" value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value })}>
            {KINDS.map((k) => (
              <option key={k.value} value={k.value}>
                {k.label}
              </option>
            ))}
          </Select>
        </div>
      </div>
      {f.kind === "bank" && (
        <div className="grid grid-cols-2 gap-3">
          <div className="flex min-w-0 flex-col gap-1.5">
            <Label htmlFor="add-account-role">Used as</Label>
            <Select id="add-account-role" value={f.role} onChange={(e) => setF({ ...f, role: e.target.value })}>
              {ROLES.map((r) => (
                <option key={r.value} value={r.value}>
                  {r.label}
                </option>
              ))}
            </Select>
          </div>
          <div className="flex min-w-0 flex-col gap-1.5">
            <Label htmlFor="add-account-last4">Last digits</Label>
            <Input id="add-account-last4" inputMode="numeric" value={f.last4} onChange={(e) => setF({ ...f, last4: e.target.value })} placeholder="1234" />
          </div>
        </div>
      )}
      {wallet && <FilingFields id="add-account" f={f} set={(x) => setF({ ...f, ...x })} />}
      {(error ?? create.error?.message) && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error ?? create.error?.message}
        </p>
      )}
      <div className="flex justify-end">
        <Button type="submit" disabled={create.isPending}>
          Add account
        </Button>
      </div>
    </form>
  );
}

function AccountRow({ a }: { a: AccountOut }) {
  const [editing, setEditing] = useState(false);
  const [f, setF] = useState<Filing>({ text_names: a.text_names ?? "", default_category: a.default_category ?? "" });
  const update = useUpdateAccount();
  const wallet = a.kind === "wallet";
  const save = (e: React.FormEvent) => {
    e.preventDefault();
    update.submit({ account_id: a.account_id, text_names: f.text_names.trim() || null, default_category: f.default_category || null }, () => setEditing(false));
  };
  return (
    <li aria-label={a.name} className="flex flex-col gap-2 py-3">
      <div className="flex items-baseline justify-between gap-3">
        <div className="min-w-0">
          <p className="m-0 truncate text-body-md font-medium text-foreground">{a.name}</p>
          <p className="m-0 text-body-sm text-muted-foreground">
            {kindLabel(a.kind)}
            {a.last_4_digits ? ` ending ${a.last_4_digits}` : ""}
            {wallet && a.text_names ? `, texts call it ${a.text_names}` : ""}
            {wallet && a.default_category ? `, payments are ${categoryLabel(a.default_category)}` : ""}
          </p>
        </div>
        {typeof a.balance_paise === "number" && <span className="shrink-0 font-mono tabular-nums text-body-md">{inr(a.balance_paise)}</span>}
      </div>
      {wallet && !editing && (
        <div>
          <Button variant="secondary" aria-label={`Edit ${a.name}`} onClick={() => setEditing(true)}>
            Edit
          </Button>
        </div>
      )}
      {wallet && editing && (
        <form onSubmit={save} noValidate aria-label={`Edit ${a.name}`} className="flex flex-col gap-3">
          <FilingFields id={`edit-${a.account_id}`} f={f} set={setF} />
          {update.error && (
            <p role="alert" className="m-0 text-body-sm text-accent-red">
              {update.error.message}
            </p>
          )}
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setEditing(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={update.isPending}>
              Save
            </Button>
          </div>
        </form>
      )}
    </li>
  );
}

/**
 * Accounts: each one and its balance, and a new one. A wallet (a railway wallet) is found by the
 * names its texts call it, since they print no digits; its payments are spending, and money into it
 * is a top-up of your own.
 */
export function AccountsSection() {
  const { data: accounts } = useAccounts();
  return (
    <section aria-labelledby="accounts-h" className="flex flex-col gap-3">
      <SectionHead id="accounts-h" title="Accounts" />
      <Panel as="div" className="flex flex-col gap-4">
        {accounts && accounts.length === 0 && <p className="m-0 text-body-md text-muted-foreground">No accounts yet. Add your bank account below.</p>}
        {accounts && accounts.length > 0 && (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {accounts.map((a) => (
              <AccountRow key={a.account_id} a={a} />
            ))}
          </ul>
        )}
        <div className="border-t border-separator pt-4">
          <AddAccount />
        </div>
      </Panel>
    </section>
  );
}
