import { useState, type FormEvent } from "react";

import { MoneyInput } from "@/components/ui/money-input";
import { Chip, Eyebrow, Panel, pillClass } from "@/components/ui/panel";
import type { AccountEarmarks, EarmarkKind } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useSetBalance } from "./api";
import { inr, instant, shortDate } from "./format";

/** Monochrome shades for what is promised; only the money left to spend gets a colour (`good`). */
const SHADES = ["bg-shade-1", "bg-shade-2", "bg-shade-3", "bg-shade-4"] as const;
const shadeOf = (kind: EarmarkKind, i: number) => (kind === "left_to_spend" ? "bg-good" : SHADES[i % SHADES.length]);

/** What the bar shows, in words: "Kotak ₹19,424: Emergency ₹20,000, Backup ₹6,345; ₹7,879 short". */
function barLabel(a: AccountEarmarks): string {
  const marks = a.earmarks.filter((e) => e.paise > 0).map((e) => `${e.label} ${inr(e.paise)}`);
  const head = `${a.name} ${inr(a.balance_paise)}`;
  const body = marks.length > 0 ? `${head}: ${marks.join(", ")}` : head;
  return a.gap ? `${body}; ${inr(a.gap.paise)} short` : body;
}

/**
 * One account as the plan splits it: a segment per earmark, sized by its share of the balance (of
 * what is promised, when that is more), the gap after the bar in red with what caused it, the
 * bank's last word when it differed from joy's, and how fresh the balance is.
 */
export function EarmarkBar({ account, unseenPaise = 0 }: { account: AccountEarmarks; unseenPaise?: number }) {
  const marks = account.earmarks.filter((e) => e.paise > 0);
  const promised = marks.reduce((s, e) => s + e.paise, 0);
  const whole = Math.max(account.balance_paise, promised, 1);
  const gap = account.gap;
  const check = account.bank_check;
  return (
    <Panel id={`account-${account.account_id}`} aria-labelledby={`account-${account.account_id}-h`} className="surface-enter flex flex-col gap-3">
      <div className="flex items-baseline justify-between gap-4">
        <h3 id={`account-${account.account_id}-h`} className="m-0 text-section-title text-foreground">
          {account.name}
        </h3>
        <span className="font-mono text-metric-md tabular-nums text-foreground">{inr(account.balance_paise)}</span>
      </div>
      <div className="flex items-center gap-1.5">
        <div className="flex h-3 min-w-0 flex-1 overflow-hidden rounded-pill bg-raised" role="img" aria-label={barLabel(account)}>
          {marks.map((e, i) => (
            <span
              key={`${e.kind}-${e.ref_id ?? i}`}
              data-earmark={e.kind}
              title={`${e.label} ${inr(e.paise)}`}
              className={cn("block h-full transition-[width] duration-180 ease-state", shadeOf(e.kind, i), i > 0 && "border-l-2 border-card")}
              style={{ width: `${(e.paise / whole) * 100}%` }}
            />
          ))}
        </div>
        {gap && <span data-gap aria-hidden className="block h-3 w-6 shrink-0 rounded-pill bg-accent-red" />}
      </div>
      <ul className="m-0 flex list-none flex-wrap gap-x-4 gap-y-1 p-0">
        {marks.map((e, i) => (
          <li key={`${e.kind}-${e.ref_id ?? i}`} className="inline-flex items-center gap-1.5 text-body-sm text-muted-foreground">
            <span aria-hidden className={cn("h-2 w-2 rounded-pill", shadeOf(e.kind, i))} />
            {e.label} <span className="font-mono tabular-nums text-foreground">{inr(e.paise)}</span>
          </li>
        ))}
      </ul>
      {gap && (
        <div className="flex flex-col gap-1">
          <p className="m-0 text-body-md font-semibold text-accent-red">{inr(gap.paise)} short</p>
          <p className="m-0 text-body-sm text-accent-red">{gap.text}</p>
          {gap.causes.length > 0 && (
            <ul className="m-0 flex list-none flex-wrap gap-1.5 p-0">
              {gap.causes.map((c) => (
                <li key={c.txn_id} data-cause={c.txn_id} className="font-mono text-label-sm tabular-nums text-accent-red">
                  {shortDate(c.on)} · {inr(c.amount_paise)} out · took {inr(c.took_paise)}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      {check && (
        <p className="m-0 text-body-sm text-muted-foreground">
          {account.name} says {inr(check.bank_paise)}; joy expected {inr(check.expected_paise)}
        </p>
      )}
      {unseenPaise > 0 && <Chip>{inr(unseenPaise)} tapped, not seen yet</Chip>}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Eyebrow plain>{account.balance_as_of ? `Balance as of ${instant(account.balance_as_of)}` : "No balance from the bank yet"}</Eyebrow>
        <SetBalance accountId={account.account_id} name={account.name} />
      </div>
    </Panel>
  );
}

/** "Set balance": the figure the bank app shows, typed in. */
function SetBalance({ accountId, name }: { accountId: string; name: string }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const write = useSetBalance();
  if (!open)
    return (
      <button type="button" className={pillClass} aria-label={`Set ${name} balance`} onClick={() => setOpen(true)}>
        Set balance
      </button>
    );
  const submit = (e: FormEvent) => {
    e.preventDefault();
    write.submit({ account_id: accountId, balance: text }, () => setOpen(false));
  };
  return (
    <form onSubmit={submit} className="flex flex-wrap items-center gap-2">
      <MoneyInput aria-label={`${name} balance`} value={text} onChange={(e) => setText(e.target.value)} className="w-36" autoFocus />
      <button type="submit" className={pillClass} disabled={write.isPending || text.trim() === ""}>
        Save
      </button>
      <button type="button" className={pillClass} onClick={() => setOpen(false)}>
        Cancel
      </button>
      {write.error && <p className="m-0 w-full text-body-sm text-accent-red">{write.error.message}</p>}
    </form>
  );
}
