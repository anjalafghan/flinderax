import { useState } from "react";
import { Lock, LockOpen, Trash2 } from "lucide-react";

import { accountApi } from "@/services/api";
import type {
  Account,
  AccountKind,
  AccountRole,
  Renewal,
} from "@/services/types";
import {
  keys,
  useAccounts,
  useDashboardHistory,
  usePlannerMutation,
} from "@/hooks/usePlanner";
import { MaturityList } from "@/components/feature/MaturityList";
import { AutoPostings } from "@/components/feature/AutoPostings";
import { Header } from "@/components/layout/Header";
import { Button } from "@/components/ui/button";
import { ResetButton } from "@/components/ui/reset-button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { InfoTip } from "@/components/ui/info-tip";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Select } from "@/components/ui/select";
import { daysAgo, formatDay } from "@/utils/dates";
import { formatINR, paiseToInput, toPaise } from "@/utils/money";
import { cn } from "@/utils/cn";
import { Banknote, Landmark, PiggyBank, Repeat } from "lucide-react";
import { MoneyCounter } from "@/components/feature/MoneyCounter";
import { partyColor, type PartyColor } from "@/utils/categoryColors";
import { PageMain } from "@/components/layout/PageMain";

/** Each kind of account wears its own colour and icon. */
const KIND_LOOK: Record<AccountKind, { color: PartyColor; Icon: typeof Lock }> = {
  bank: { color: "sky", Icon: Landmark },
  cash: { color: "sun", Icon: Banknote },
  fd: { color: "grape", Icon: PiggyBank },
  rd: { color: "berry", Icon: Repeat },
};
const ROLE_PILL: Record<AccountRole, string> = {
  spending: "pill pill-coral",
  reserve: "pill pill-sky",
  other: "",
};

const KIND_LABEL: Record<AccountKind, string> = {
  bank: "Bank account",
  cash: "Cash",
  fd: "Fixed deposit",
  rd: "Recurring deposit",
};
const ROLE_LABEL: Record<AccountRole, string> = {
  spending: "Spending account (salary, SIP, spending pot)",
  reserve: "Reserve (savings, card bills, needs)",
  other: "Other",
};
const ROLE_SHORT: Record<AccountRole, string> = {
  spending: "Spending",
  reserve: "Reserve",
  other: "",
};
const RENEWAL_LABEL: Record<Renewal, string> = {
  payout: "Pay out principal + interest at maturity",
  renew_principal: "Renew the principal, pay out the interest",
  renew_all: "Renew principal + interest together",
};
const STALE_DAYS = 7;

/**
 * "" -> null (no digits set); "1234" -> "1234"; "1234, 5678" (the account, then its debit card,
 * whose alerts carry the card's digits) -> "1234, 5678"; anything else -> undefined (invalid).
 */
const parseLast4 = (v: string): string | null | undefined => {
  const groups = v.split(/[\s,]+/).filter(Boolean);
  if (groups.length === 0) return null;
  if (groups.length > 4 || !groups.every((g) => /^\d{4}$/.test(g)))
    return undefined;
  return groups.join(", ");
};
const LAST4_ERROR =
  "Last 4 digits must be 4 numbers; add a debit card's after a comma.";

/** Role, where an FD is held, rate, maturity and what happens when it matures. */
function AccountDetails({
  account,
  accounts,
}: {
  account: Account;
  accounts: Account[];
}) {
  const isDeposit = account.kind === "fd" || account.kind === "rd";
  const [role, setRole] = useState<AccountRole>(account.role);
  const [institution, setInstitution] = useState(account.institution ?? "");
  const [rate, setRate] = useState(
    account.interest_bps == null ? "" : String(account.interest_bps / 100),
  );
  const [maturity, setMaturity] = useState(account.maturity_date ?? "");
  const [renewal, setRenewal] = useState<Renewal>(account.renewal);
  const [payout, setPayout] = useState(account.payout_account_id ?? "");
  const [last4, setLast4] = useState(account.last_4_digits ?? "");
  const [forDates, setForDates] = useState(account.purpose === "dates");
  const [error, setError] = useState<string | null>(null);
  const save = usePlannerMutation(accountApi.update, [keys.accounts], {
    success: "Saved",
  });

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const pct = rate.trim() ? Number(rate) : null;
    const digits = parseLast4(last4);
    if (pct !== null && !(pct >= 0))
      return setError("Interest rate must be a number.");
    if (digits === undefined) return setError(LAST4_ERROR);
    setError(null);
    save.mutate({
      account_id: account.account_id,
      name: account.name,
      kind: account.kind,
      locked: account.locked,
      role: isDeposit ? "other" : role,
      institution: institution.trim() || null,
      last_4_digits: digits,
      interest_bps: isDeposit && pct !== null ? Math.round(pct * 100) : null,
      maturity_date: isDeposit && maturity ? maturity : null,
      renewal,
      payout_account_id: isDeposit && payout ? payout : null,
      purpose: isDeposit && forDates ? "dates" : null,
    });
  };

  const others = accounts.filter(
    (a) => a.account_id !== account.account_id && !a.locked,
  );
  return (
    <details className="border-t border-border pt-3 text-sm">
      <summary className="cursor-pointer font-medium">Details</summary>
      <form onSubmit={submit} className="form-grid mt-5" noValidate>
        {!isDeposit && (
          <div className="field col-span-full">
            <div className="flex items-center gap-1.5">
              <Label htmlFor={`role-${account.account_id}`}>
                What is it for?
              </Label>
              <InfoTip text="Spending account: salary lands here and the SIP debits from here, so what's left is your spending pot. Reserve: your savings, which pay card bills and needs." />
            </div>
            <Select
              id={`role-${account.account_id}`}
              value={role}
              onChange={(e) => setRole(e.target.value as AccountRole)}
            >
              {(Object.keys(ROLE_LABEL) as AccountRole[]).map((r) => (
                <option key={r} value={r}>
                  {ROLE_LABEL[r]}
                </option>
              ))}
            </Select>
          </div>
        )}
        <div className="field">
          <Label htmlFor={`inst-${account.account_id}`}>
            {isDeposit ? "Where is it held?" : "Bank / branch (optional)"}
          </Label>
          <Input
            id={`inst-${account.account_id}`}
            value={institution}
            onChange={(e) => setInstitution(e.target.value)}
            placeholder="e.g. SBI, Post Office"
          />
        </div>
        <div className="field">
          <Label htmlFor={`l4-${account.account_id}`}>
            Last 4 digits of account, then debit card (optional)
          </Label>
          <Input
            id={`l4-${account.account_id}`}
            inputMode="numeric"
            maxLength={24}
            value={last4}
            onChange={(e) => setLast4(e.target.value)}
            placeholder="e.g. 1234, 5678"
          />
        </div>
        {isDeposit && (
          <>
            <div className="field">
              <Label htmlFor={`rate-${account.account_id}`}>
                Interest rate %
              </Label>
              <Input
                id={`rate-${account.account_id}`}
                inputMode="decimal"
                value={rate}
                onChange={(e) => setRate(e.target.value)}
                placeholder="6.35"
              />
            </div>
            <div className="field">
              <Label htmlFor={`mat-${account.account_id}`}>Matures on</Label>
              <Input
                id={`mat-${account.account_id}`}
                type="date"
                value={maturity}
                onChange={(e) => setMaturity(e.target.value)}
              />
            </div>
            <div className="field">
              <div className="flex items-center gap-1.5">
                <Label htmlFor={`ren-${account.account_id}`}>At maturity</Label>
                <InfoTip text="Used in the projections. Interest compounds quarterly, the usual convention for Indian FDs and RDs." />
              </div>
              <Select
                id={`ren-${account.account_id}`}
                value={renewal}
                onChange={(e) => setRenewal(e.target.value as Renewal)}
              >
                {(Object.keys(RENEWAL_LABEL) as Renewal[]).map((r) => (
                  <option key={r} value={r}>
                    {RENEWAL_LABEL[r]}
                  </option>
                ))}
              </Select>
            </div>
            <div className="field col-span-full">
              <Label htmlFor={`pay-${account.account_id}`}>
                Payout goes to
              </Label>
              <Select
                id={`pay-${account.account_id}`}
                value={payout}
                onChange={(e) => setPayout(e.target.value)}
              >
                <option value="">Reserve account</option>
                {others.map((a) => (
                  <option key={a.account_id} value={a.account_id}>
                    {a.name}
                  </option>
                ))}
              </Select>
            </div>
            <div className="field col-span-full">
              <label className="flex items-center gap-2 text-body-md text-foreground">
                <input
                  type="checkbox"
                  checked={forDates}
                  onChange={(e) => setForDates(e.target.checked)}
                  className="h-4 w-4 accent-brand"
                />
                Kept for Dates (a trips RD)
              </label>
              <p className="m-0 text-[13px] text-muted-foreground">
                What goes into it each month comes out of the Dates budget, not your savings. Add the monthly
                payment into it under Fixed payments.
              </p>
            </div>
          </>
        )}
        {error && (
          <p role="alert" className="col-span-full text-sm text-destructive">
            {error}
          </p>
        )}
        <div className="form-actions">
          <ResetButton
            label="Undo my edits"
            onReset={() => {
              setRole(account.role);
              setInstitution(account.institution ?? "");
              setRate(
                account.interest_bps == null
                  ? ""
                  : String(account.interest_bps / 100),
              );
              setMaturity(account.maturity_date ?? "");
              setRenewal(account.renewal);
              setPayout(account.payout_account_id ?? "");
              setLast4(account.last_4_digits ?? "");
              setForDates(account.purpose === "dates");
              setError(null);
            }}
          />
          <Button type="submit" disabled={save.isPending}>
            Save details
          </Button>
        </div>
      </form>
    </details>
  );
}

function AccountRow({
  account,
  accounts,
}: {
  account: Account;
  accounts: Account[];
}) {
  const [balance, setBalance] = useState(paiseToInput(account.balance_paise));
  const refresh = [keys.accounts];
  const updateBalance = usePlannerMutation(
    (paise: number) => accountApi.updateBalance(account.account_id, paise),
    refresh,
    { success: "Balance updated. Fresh numbers!" },
  );
  const toggleLock = usePlannerMutation(
    () =>
      accountApi.update({
        account_id: account.account_id,
        name: account.name,
        kind: account.kind,
        locked: !account.locked,
        role: account.role,
        institution: account.institution,
        last_4_digits: account.last_4_digits,
        interest_bps: account.interest_bps,
        maturity_date: account.maturity_date,
        renewal: account.renewal,
        payout_account_id: account.payout_account_id,
        purpose: account.purpose ?? null,
      }),
    refresh,
  );
  const remove = usePlannerMutation(
    () => accountApi.remove(account.account_id),
    refresh,
    {
      success: "Account removed",
    },
  );

  const parsed = toPaise(balance);
  const dirty = parsed !== null && parsed !== account.balance_paise;
  const age = daysAgo(account.updated_at);
  const stale = !account.locked && age > STALE_DAYS;
  const look = KIND_LOOK[account.kind];

  return (
    <li className="ledger-row flex-col items-stretch gap-3">
      <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-1">
        <div className="flex min-w-0 items-start gap-3 max-sm:basis-full">
          <span
            aria-hidden
            className="grid h-10 w-10 shrink-0 place-items-center rounded-2xl text-background"
            style={{
              background: partyColor(look.color),
            }}
          >
            <look.Icon className="h-5 w-5" />
          </span>
          <div className="min-w-0">
          <p className="truncate text-[15px] font-medium" title={account.name}>
            {account.name}
            {ROLE_SHORT[account.role] && (
              <span className={cn("ml-2", ROLE_PILL[account.role])}>
                {ROLE_SHORT[account.role]}
              </span>
            )}
          </p>
          <p className="text-[13px] leading-snug text-muted-foreground">
            {KIND_LABEL[account.kind]}
            {account.institution && ` · ${account.institution}`}
            {account.last_4_digits && ` · ••${account.last_4_digits}`}
            {account.interest_bps != null &&
              ` · ${(account.interest_bps / 100).toFixed(2)}%`}
            {account.maturity_date &&
              ` · matures ${formatDay(account.maturity_date)} ${account.maturity_date.slice(0, 4)}`}
            {account.purpose === "dates" && " · kept for Dates"}
          </p>
          </div>
        </div>
        <p
          className={cn(
            "shrink-0 font-display text-lg tabular-nums max-sm:pl-[52px]",
            account.balance_paise < 0 && "text-over",
          )}
        >
          {formatINR(account.balance_paise)}
        </p>
      </div>

      <div className="flex flex-wrap items-end gap-2">
        <div className="field min-w-32 flex-1">
          <Label htmlFor={`bal-${account.account_id}`} className="text-xs">
            Balance now
          </Label>
          <MoneyInput
            id={`bal-${account.account_id}`}
            value={balance}
            onChange={(e) => setBalance(e.target.value)}
            aria-invalid={parsed === null}
          />
        </div>
        <Button
          size="sm"
          disabled={!dirty || updateBalance.isPending}
          onClick={() => parsed !== null && updateBalance.mutate(parsed)}
        >
          Update
        </Button>
        {balance !== paiseToInput(account.balance_paise) && (
          <ResetButton
            label="Revert"
            onReset={() => setBalance(paiseToInput(account.balance_paise))}
          />
        )}
        <Button
          size="sm"
          variant="outline"
          onClick={() => toggleLock.mutate(undefined)}
          disabled={toggleLock.isPending}
          title={
            account.locked
              ? "Locked: not counted in Safe to Spend. Click to unlock."
              : "Counted in Safe to Spend. Click to lock."
          }
        >
          {account.locked ? (
            <Lock className="mr-1.5 h-4 w-4" />
          ) : (
            <LockOpen className="mr-1.5 h-4 w-4" />
          )}
          {account.locked ? "Locked" : "Spendable"}
        </Button>
        <Button
          size="icon"
          variant="ghost"
          className="h-9 w-9 max-md:h-11 max-md:w-11"
          aria-label={`Remove ${account.name}`}
          onClick={() =>
            window.confirm(
              `Remove "${account.name}"? Payments tied to it become "any account".`,
            ) && remove.mutate(undefined)
          }
        >
          <Trash2 className="h-4 w-4" />
        </Button>
      </div>
      <p
        className={cn(
          "text-[13px] leading-snug",
          stale ? "font-medium text-warn" : "text-muted-foreground",
        )}
      >
        {age === 0
          ? "Updated today"
          : `Updated ${age} day${age === 1 ? "" : "s"} ago`}
        {stale && ", update it for a reliable number"}
      </p>
      <AccountDetails account={account} accounts={accounts} />
    </li>
  );
}

function AddAccountForm({ accounts }: { accounts: Account[] }) {
  const [name, setName] = useState("");
  const [kind, setKind] = useState<AccountKind>("bank");
  const [balance, setBalance] = useState("");
  const [role, setRole] = useState<AccountRole>("other");
  const [locked, setLocked] = useState<boolean | null>(null); // null = default for the kind
  const [institution, setInstitution] = useState("");
  const [last4, setLast4] = useState("");
  const [rate, setRate] = useState("");
  const [maturity, setMaturity] = useState("");
  const [renewal, setRenewal] = useState<Renewal>("payout");
  const [payout, setPayout] = useState("");
  const [error, setError] = useState<string | null>(null);
  const create = usePlannerMutation(accountApi.create, [keys.accounts], {
    success: "Account added. Welcome aboard!",
  });

  const isSavings = kind === "fd" || kind === "rd";

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const paise = balance.trim() ? toPaise(balance) : 0;
    const pct = rate.trim() ? Number(rate) : null;
    if (!name.trim()) return setError("Give the account a name.");
    if (paise === null) return setError("Balance must be an amount.");
    const digits = parseLast4(last4);
    if (pct !== null && !(pct >= 0))
      return setError("Interest rate must be a number.");
    if (digits === undefined) return setError(LAST4_ERROR);
    setError(null);
    create.mutate(
      {
        name: name.trim(),
        kind,
        balance_paise: paise,
        locked: locked ?? undefined,
        role: isSavings ? "other" : role,
        institution: institution.trim() || null,
        last_4_digits: digits,
        interest_bps: isSavings && pct !== null ? Math.round(pct * 100) : null,
        maturity_date: isSavings && maturity ? maturity : null,
        renewal: isSavings ? renewal : "payout",
        payout_account_id: isSavings && payout ? payout : null,
      },
      {
        onSuccess: () => {
          setName("");
          setBalance("");
          setRate("");
          setMaturity("");
          setInstitution("");
          setLast4("");
          setLocked(null);
          setPayout("");
        },
      },
    );
  };

  return (
    <Card>
      <CardHeader className="pb-4">
        <CardTitle className="text-[32px]">
          <span className="brand-text">Add an account</span>
        </CardTitle>
      </CardHeader>
      <CardContent>
        <form onSubmit={submit} className="form-grid" noValidate>
          <div className="field">
            <Label htmlFor="acc-name">Name</Label>
            <Input
              id="acc-name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. HDFC Savings"
            />
          </div>
          <div className="field">
            <Label htmlFor="acc-kind">Type</Label>
            <Select
              id="acc-kind"
              value={kind}
              onChange={(e) => setKind(e.target.value as AccountKind)}
            >
              {(Object.keys(KIND_LABEL) as AccountKind[]).map((k) => (
                <option key={k} value={k}>
                  {KIND_LABEL[k]}
                </option>
              ))}
            </Select>
          </div>
          <div className="field">
            <Label htmlFor="acc-balance">Balance</Label>
            <MoneyInput
              id="acc-balance"
              value={balance}
              onChange={(e) => setBalance(e.target.value)}
            />
          </div>
          <div className="field">
            <Label htmlFor="acc-last4">
              Last 4 digits of account, then debit card (optional)
            </Label>
            <Input
              id="acc-last4"
              inputMode="numeric"
              maxLength={24}
              value={last4}
              onChange={(e) => setLast4(e.target.value)}
              placeholder="e.g. 1234, 5678"
            />
          </div>
          {!isSavings ? (
            <div className="field">
              <Label htmlFor="acc-role">What is it for?</Label>
              <Select
                id="acc-role"
                value={role}
                onChange={(e) => setRole(e.target.value as AccountRole)}
              >
                {(Object.keys(ROLE_LABEL) as AccountRole[]).map((r) => (
                  <option key={r} value={r}>
                    {ROLE_LABEL[r]}
                  </option>
                ))}
              </Select>
            </div>
          ) : (
            <label className="col-span-full flex items-start gap-3 text-sm">
              <input
                type="checkbox"
                checked={locked ?? true}
                onChange={(e) => setLocked(e.target.checked)}
                className="mt-0.5 h-4 w-4 accent-brand"
              />
              Don't touch (locked, left out of Safe to Spend)
            </label>
          )}
          {isSavings && (
            <>
              <div className="field">
                <Label htmlFor="acc-inst">Where is it held?</Label>
                <Input
                  id="acc-inst"
                  value={institution}
                  onChange={(e) => setInstitution(e.target.value)}
                  placeholder="e.g. SBI, Post Office"
                />
              </div>
              <div className="field">
                <Label htmlFor="acc-rate">Interest rate % (optional)</Label>
                <Input
                  id="acc-rate"
                  inputMode="decimal"
                  value={rate}
                  onChange={(e) => setRate(e.target.value)}
                  placeholder="7.1"
                />
              </div>
              <div className="field">
                <Label htmlFor="acc-maturity">Maturity date (optional)</Label>
                <Input
                  id="acc-maturity"
                  type="date"
                  value={maturity}
                  onChange={(e) => setMaturity(e.target.value)}
                />
              </div>
              <div className="field">
                <Label htmlFor="acc-renewal">At maturity</Label>
                <Select
                  id="acc-renewal"
                  value={renewal}
                  onChange={(e) => setRenewal(e.target.value as Renewal)}
                >
                  {(Object.keys(RENEWAL_LABEL) as Renewal[]).map((r) => (
                    <option key={r} value={r}>
                      {RENEWAL_LABEL[r]}
                    </option>
                  ))}
                </Select>
              </div>
              <div className="field">
                <Label htmlFor="acc-payout">Payout goes to</Label>
                <Select
                  id="acc-payout"
                  value={payout}
                  onChange={(e) => setPayout(e.target.value)}
                >
                  <option value="">Reserve account</option>
                  {accounts
                    .filter((a) => !a.locked)
                    .map((a) => (
                      <option key={a.account_id} value={a.account_id}>
                        {a.name}
                      </option>
                    ))}
                </Select>
              </div>
            </>
          )}
          {kind === "rd" && (
            <p className="col-span-full max-w-prose text-sm leading-snug text-muted-foreground">
              The monthly instalment goes on the Plan page as a fixed payment
              that goes into this RD, so the projection grows it and it counts
              against your savings.
            </p>
          )}
          {error && (
            <p role="alert" className="col-span-full text-sm text-destructive">
              {error}
            </p>
          )}
          <div className="form-actions">
            <ResetButton
              label="Clear"
              onReset={() => {
                setName("");
                setKind("bank");
                setBalance("");
                setRole("other");
                setLocked(null);
                setInstitution("");
                setLast4("");
                setRate("");
                setMaturity("");
                setRenewal("payout");
                setPayout("");
                setError(null);
              }}
            />
            <Button type="submit" disabled={create.isPending}>
              {create.isPending ? "Adding..." : "Add account"}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

export default function AccountsPage() {
  const { data: accounts, isLoading, isError } = useAccounts();
  const { data: history } = useDashboardHistory(12);
  const spendable =
    accounts?.filter((a) => a.kind === "bank" || a.kind === "cash") ?? [];
  const savings =
    accounts?.filter((a) => a.kind === "fd" || a.kind === "rd") ?? [];

  return (
    <div className="min-h-screen text-foreground">
      <Header />
      <PageMain className="page stack page-narrow">
        <div>
          <h1 className="page-title">Accounts</h1>
          <p className="page-sub">
            Mark one account as your spending account and one as your reserve.
            Locked accounts (like an FD) are never counted as spendable.
          </p>
        </div>

        {isLoading && (
          <div className="h-24 animate-pulse rounded-xl bg-muted/40" />
        )}
        {isError && <p className="text-destructive">Couldn't load accounts.</p>}

        {accounts && (
          <>
            <Card>
              <CardHeader className="pb-4">
                <CardTitle className="text-[32px]">
                  <span className="brand-text">Bank &amp; cash</span>
                </CardTitle>
                {spendable.length > 0 && (
                  <p className="font-serif-num text-3xl font-semibold">
                    <MoneyCounter
                      paise={spendable.reduce((t, a) => t + a.balance_paise, 0)}
                    />{" "}
                    <span className="font-sans text-sm font-medium text-muted-foreground">
                      in all
                    </span>
                  </p>
                )}
              </CardHeader>
              <CardContent>
                {spendable.length === 0 ? (
                  <p className="empty-note">No accounts yet.</p>
                ) : (
                  <ul className="ledger">
                    {spendable.map((a) => (
                      <AccountRow
                        key={a.account_id}
                        account={a}
                        accounts={accounts}
                      />
                    ))}
                  </ul>
                )}
              </CardContent>
            </Card>
            <Card>
              <CardHeader className="pb-4">
                <CardTitle className="text-[32px]">
                  <span className="brand-text">Deposits (FD / RD)</span>
                </CardTitle>
              </CardHeader>
              <CardContent>
                {savings.length === 0 ? (
                  <p className="empty-note">No deposits yet.</p>
                ) : (
                  <ul className="ledger">
                    {savings.map((a) => (
                      <AccountRow
                        key={a.account_id}
                        account={a}
                        accounts={accounts}
                      />
                    ))}
                  </ul>
                )}
              </CardContent>
            </Card>
          </>
        )}

        {history && <MaturityList items={history.maturities} />}
        {history && (
          <AutoPostings
            items={history.auto_postings}
            enabled={history.auto_post}
          />
        )}

        <AddAccountForm accounts={accounts ?? []} />
      </PageMain>
    </div>
  );
}
