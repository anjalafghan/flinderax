import { useState } from "react";
import { useLocation } from "react-router-dom";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, pillClass, SectionHead } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { Sheet } from "@/components/ui/sheet";
import { toast } from "@/components/ui/toast";
import type { AccountOut } from "@/services/generated";
import { moneyKeys, useAccounts, useWrite } from "../api";
import { inr } from "../format";
import { SaveAnyway } from "../SaveAnyway";
import { cn } from "@/utils/cn";
import { AccountSheet, FilingFields } from "./AccountSheet";
import { accountDetails, KINDS } from "./accountWords";
import { percentToBps } from "./percent";

const ROLES = [
  { value: "spending", label: "Spending" },
  { value: "reserve", label: "Savings (reserve)" },
  { value: "other", label: "Neither" },
] as const;

const useCreateAccount = () => useWrite<Record<string, string | boolean | number>, { account_id: string }>("/api/account/create", [moneyKeys.accounts]);

const RENEWALS = [
  { value: "payout", label: "Pay out at maturity" },
  { value: "renew_principal", label: "Renew the deposit, pay out the interest" },
  { value: "renew_all", label: "Renew deposit and interest" },
] as const;

const blank = {
  name: "",
  kind: "bank",
  role: "other",
  last4: "",
  text_names: "",
  default_category: "",
  institution: "",
  balance: "",
  rate: "",
  maturity: "",
  renewal: "payout",
  payout: "",
  dates: false,
  locked: true,
};

function AddAccount({ onDone }: { onDone: () => void }) {
  const [f, setF] = useState(blank);
  const [error, setError] = useState<string | null>(null);
  const create = useCreateAccount();
  const { data: accounts } = useAccounts();
  const wallet = f.kind === "wallet";
  const deposit = f.kind === "fd" || f.kind === "rd";
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!f.name.trim()) return setError("Give it a name.");
    setError(null);
    const body: Record<string, string | boolean | number> = { name: f.name.trim(), kind: f.kind, role: f.kind === "bank" ? f.role : "other" };
    if (f.kind === "bank" && f.last4.trim()) body.last_4_digits = f.last4.trim();
    if (wallet && f.text_names.trim()) body.text_names = f.text_names.trim();
    if (wallet && f.default_category) body.default_category = f.default_category;
    if (f.institution.trim()) body.institution = f.institution.trim();
    // As typed: the server reads the rupees and refuses an amount it can't.
    if (f.balance.trim()) body.balance = f.balance.trim();
    if (deposit) {
      if (f.rate.trim()) {
        const bps = percentToBps(f.rate);
        if (bps === null) return setError("Type the rate as a percent from 0 to 100, like 7.1.");
        body.interest_bps = bps;
      }
      if (f.maturity) body.maturity_date = f.maturity;
      if (f.renewal !== "payout") body.renewal = f.renewal;
      if (f.payout) body.payout_account_id = f.payout;
      if (f.dates) body.purpose = "dates";
      if (!f.locked) body.locked = false;
    }
    create.submit(body, () => {
      toast.success("Saved");
      onDone();
    });
  };
  return (
    <form onSubmit={submit} noValidate aria-label="Add account" className="flex flex-col gap-3">
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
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
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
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
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="add-account-institution">Bank or provider (optional)</Label>
          <Input id="add-account-institution" value={f.institution} onChange={(e) => setF({ ...f, institution: e.target.value })} placeholder="HDFC Bank" />
        </div>
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="add-account-balance">Balance now (optional)</Label>
          <MoneyInput id="add-account-balance" value={f.balance} onChange={(e) => setF({ ...f, balance: e.target.value })} />
        </div>
      </div>
      {deposit && (
        <>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex min-w-0 flex-col gap-1.5">
              <Label htmlFor="add-account-rate">Interest rate, % a year</Label>
              <Input id="add-account-rate" inputMode="decimal" value={f.rate} onChange={(e) => setF({ ...f, rate: e.target.value })} placeholder="7.1" />
            </div>
            <div className="flex min-w-0 flex-col gap-1.5">
              <Label htmlFor="add-account-maturity">Matures on</Label>
              <Input id="add-account-maturity" type="date" value={f.maturity} onChange={(e) => setF({ ...f, maturity: e.target.value })} />
            </div>
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex min-w-0 flex-col gap-1.5">
              <Label htmlFor="add-account-renewal">At maturity</Label>
              <Select id="add-account-renewal" value={f.renewal} onChange={(e) => setF({ ...f, renewal: e.target.value })}>
                {RENEWALS.map((r) => (
                  <option key={r.value} value={r.value}>
                    {r.label}
                  </option>
                ))}
              </Select>
            </div>
            <div className="flex min-w-0 flex-col gap-1.5">
              <Label htmlFor="add-account-payout">Pays out to</Label>
              <Select id="add-account-payout" value={f.payout} onChange={(e) => setF({ ...f, payout: e.target.value })}>
                <option value="">No set account</option>
                {(accounts ?? []).map((a) => (
                  <option key={a.account_id} value={a.account_id}>
                    {a.name}
                  </option>
                ))}
              </Select>
            </div>
          </div>
          <label className="flex min-h-11 items-center gap-2 text-body-md">
            <input type="checkbox" checked={f.dates} onChange={(e) => setF({ ...f, dates: e.target.checked })} />
            Kept for Dates
          </label>
          <label className="flex min-h-11 items-center gap-2 text-body-md">
            <input type="checkbox" checked={f.locked} onChange={(e) => setF({ ...f, locked: e.target.checked })} />
            Locked (not counted as money to spend)
          </label>
        </>
      )}
      {wallet && <FilingFields id="add-account" f={f} set={(x) => setF({ ...f, ...x })} />}
      {(error ?? create.error?.message) && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error ?? create.error?.message}
        </p>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        <SaveAnyway write={create} />
        <Button type="submit" variant="solid" disabled={create.isPending}>
          Add account
        </Button>
      </div>
    </form>
  );
}

function AccountRow({ a, onOpen }: { a: AccountOut; onOpen: () => void }) {
  return (
    <li aria-label={a.name}>
      <button type="button" aria-haspopup="dialog" aria-label={`Edit ${a.name}`} onClick={onOpen} className="flex min-h-14 w-full items-baseline justify-between gap-3 py-3 text-left hover:bg-raised">
        <span className="flex min-w-0 flex-col">
          <span className="truncate text-body-md font-medium text-foreground">{a.name}</span>
          <span className="break-words text-body-sm text-muted-foreground">{accountDetails(a)}</span>
        </span>
        {typeof a.balance_paise === "number" && <span className="shrink-0 font-mono tabular-nums text-body-md">{inr(a.balance_paise)}</span>}
      </button>
    </li>
  );
}

/**
 * Under Money › Accounts: every account as a row that opens it, and a new one. A wallet (a railway
 * wallet) is found by the names its texts call it, since they print no digits; its payments are
 * spending, and money into it is a top-up of your own. A link to `#new-account` opens the new one.
 */
export function AccountsSection() {
  const { data: accounts } = useAccounts();
  const { hash, key } = useLocation();
  const [adding, setAdding] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  // Each arrival by such a link opens it once: adjusted while drawing, not in an effect.
  const [seen, setSeen] = useState<string | null>(null);
  if (hash === "#new-account" && seen !== key) {
    setSeen(key);
    setAdding(true);
  }
  const open = accounts?.find((a) => a.account_id === openId);
  return (
    <section id="add-account" aria-labelledby="add-account-h" className="flex scroll-mt-4 flex-col gap-3">
      <SectionHead id="add-account-h" title="Add or edit an account" />
      <Panel as="div" className="flex flex-col gap-4">
        {accounts && accounts.length === 0 && <p className="m-0 text-body-md text-muted-foreground">No accounts yet. Add your bank account.</p>}
        {accounts && accounts.length > 0 && (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {accounts.map((a) => (
              <AccountRow key={a.account_id} a={a} onOpen={() => setOpenId(a.account_id)} />
            ))}
          </ul>
        )}
        <div id="new-account">
          <button type="button" aria-haspopup="dialog" className={cn(pillClass, "min-h-11 px-5")} onClick={() => setAdding(true)}>
            Add an account
          </button>
        </div>
      </Panel>
      {adding && (
        <Sheet title="Add an account" onClose={() => setAdding(false)}>
          <AddAccount onDone={() => setAdding(false)} />
        </Sheet>
      )}
      {open && <AccountSheet account={open} onDone={() => setOpenId(null)} />}
    </section>
  );
}
