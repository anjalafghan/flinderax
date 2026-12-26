import { useState, type FormEvent } from "react";

import { Button } from "@/components/ui/button";
import { MoneyInput } from "@/components/ui/money-input";
import { toast } from "@/components/ui/toast";
import { Chip, Eyebrow, Panel, pillClass } from "@/components/ui/panel";
import type { AccountEarmarks, Earmark, EarmarkKind, EnvelopeOut, MoveRow } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useSetBalance } from "./api";
import { inr, instant } from "./format";
import { MovedLess } from "./MovedLess";
import { purposeOf, share } from "./purpose";
import { useMovedBack } from "./wants/api";
import { earmarkText } from "./words";

/** How many lines show before "Show more". */
const LINES = 5;
/** Money waiting for a move comes first: it is the one line with something to do. */
const first = (kind: EarmarkKind) => (kind === "to_move_back" ? 0 : 1);

/** What the bar shows, in words: "Kotak ₹20,464: Emergency ₹20,000, Backup ₹6,345; ₹6,839 short". */
function barLabel(a: AccountEarmarks, envelopes: EnvelopeOut[] | undefined): string {
  const marks = a.earmarks.filter((e) => e.paise > 0).map((e) => earmarkText(e, envelopes));
  const head = `${a.name} ${inr(a.balance_paise)}`;
  const body = marks.length > 0 ? `${head}: ${marks.join(", ")}` : head;
  return a.gap ? `${body}; ${inr(a.gap.paise)} short` : body;
}

/**
 * One account as the plan splits it: a segment per earmark, sized by its share of the balance (of
 * what is promised, when that is more), the gap after the bar in red with what caused it, the
 * bank's last word when it differed from joy's, and how fresh the balance is.
 */
export function EarmarkBar({
  account,
  unseenPaise = 0,
  partlySeen = [],
  envelopes,
}: {
  account: AccountEarmarks;
  unseenPaise?: number;
  partlySeen?: MoveRow[];
  /** The wants' envelopes: what each saves a month, for its line (O-3). Left out until they have loaded: an envelope then reads plainly ("Birthday ₹X"), never one wording and then another. */
  envelopes?: EnvelopeOut[];
}) {
  const marks = account.earmarks.filter((e) => e.paise > 0);
  // The bar's scale only: the server adds up what is promised (`promised_paise`).
  const whole = Math.max(account.balance_paise, account.promised_paise, 1);
  const gap = account.gap;
  const [all, setAll] = useState(false);
  const lines = [...marks].sort((a, b) => first(a.kind) - first(b.kind));
  const shown = all || lines.length <= LINES + 1 ? lines : lines.slice(0, LINES);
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
        <div className="flex h-3 min-w-0 flex-1 overflow-hidden rounded-pill bg-raised" role="img" aria-label={barLabel(account, envelopes)}>
          {marks.map((e, i) => (
            <span
              key={`${e.kind}-${e.ref_id ?? i}`}
              data-earmark={e.kind}
              title={earmarkText(e, envelopes)}
              className={cn("block h-full transition-[width] duration-180 ease-state", purposeOf(e.kind), i > 0 && "border-l-2 border-card")}
              style={{ width: `${(e.paise / whole) * 100}%` }}
            />
          ))}
        </div>
        {gap && <span data-gap aria-hidden className="block h-3 w-6 shrink-0 rounded-pill bg-accent-red" />}
      </div>
      <ul className="m-0 flex list-none flex-col gap-1.5 p-0">
        {shown.map((e, i) => (
          <li key={`${e.kind}-${e.ref_id ?? i}`} className="flex items-center justify-between gap-3 text-body-sm text-muted-foreground">
            <span className={cn("min-w-0 items-center gap-1.5", e.kind === "to_move_back" ? "grid grid-cols-[auto_minmax(0,1fr)]" : "inline-flex flex-wrap")}>
            <span aria-hidden className={cn("h-2 w-2 shrink-0 rounded-pill", purposeOf(e.kind))} />
            {e.kind === "to_move_back" && e.ref_id ? (
              <WaitingToMove earmark={e} id={e.ref_id} />
            ) : e.kind === "envelope" ? (
              earmarkText(e, envelopes)
            ) : (
              <>
                {e.label} <span className="font-mono tabular-nums text-foreground">{inr(e.paise)}</span>
              </>
            )}
            </span>
            <span className="shrink-0 font-mono tabular-nums">{share(e.paise, whole)}</span>
          </li>
        ))}
      </ul>
      {shown.length < lines.length && (
        <button type="button" className={cn(pillClass, "self-start")} onClick={() => setAll(true)}>
          Show {lines.length - shown.length} more
        </button>
      )}
      {gap && (
        <div className="flex flex-col gap-1">
          <p className="m-0 text-body-md font-semibold text-accent-red">{inr(gap.paise)} short</p>
          {/* One explanation (S2-R38): the engine's sentence, only when it names what caused the gap. */}
          {(gap.causes.length > 0 || (gap.recent_paise ?? 0) > 0) && <p className="m-0 text-body-sm text-accent-red">{gap.text}</p>}
        </div>
      )}
      {check && (
        <p className="m-0 text-body-sm text-muted-foreground">
          {account.name} says {inr(check.bank_paise)}; joy expected {inr(check.expected_paise)}
        </p>
      )}
      {/* The gap already says it when the unseen tap is what it is short by (S2-R47). */}
      {(unseenPaise > 0 || partlySeen.length > 0) && (
        <div className="flex flex-wrap items-center gap-2">
          {unseenPaise > 0 && !gap?.causes.some((c) => c.tapped) && <Chip>{inr(unseenPaise)} tapped, not seen yet</Chip>}
          {partlySeen.map((m) => (
            <MovedLess key={m.move_id} tap={m} name={account.name} />
          ))}
        </div>
      )}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Eyebrow plain>{account.balance_as_of ? `Balance as of ${instant(account.balance_as_of)}` : "No balance from the bank yet"}</Eyebrow>
        <div className="flex flex-wrap items-center gap-2">
          {/* A shortfall no withdrawal shows, new since the questions' window began (S3-R2): what to do. */}
          {(gap?.recent_paise ?? 0) > 0 && <span className="text-body-sm text-accent-red">Check {account.name}'s balance or import a statement</span>}
          <SetBalance accountId={account.account_id} name={account.name} />
        </div>
      </div>
    </Panel>
  );
}

/** "Waiting to move: ₹2,619.05 taken back from Birthday — tap I moved it" (O-3), with the button. */
function WaitingToMove({ earmark, id }: { earmark: Earmark; id: string }) {
  const moved = useMovedBack();
  return (
    <>
      <span>{earmarkText(earmark)} — tap</span>
      <button type="button" className={cn(pillClass, "col-start-2 justify-self-start")} disabled={moved.isPending} onClick={() => moved.submit({ take_back_id: id })}>
        I moved it
      </button>
      {moved.error && <span className="col-start-2 text-accent-red">{moved.error.message}</span>}
    </>
  );
}

/** "Set balance": opens the one balance form in place. */
function SetBalance({ accountId, name }: { accountId: string; name: string }) {
  const [open, setOpen] = useState(false);
  if (!open)
    return (
      <button type="button" className={pillClass} aria-label={`Set ${name} balance`} onClick={() => setOpen(true)}>
        Set balance
      </button>
    );
  return <BalanceForm accountId={accountId} name={name} onDone={() => setOpen(false)} />;
}

/** The figure the bank app shows, typed in. Used on an account's bar and in its sheet. */
export function BalanceForm({ accountId, name, inSheet, onDone }: { accountId: string; name: string; inSheet?: boolean; onDone: () => void }) {
  const [text, setText] = useState("");
  const write = useSetBalance();
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (write.isPending || text.trim() === "") return;
    write.submit({ account_id: accountId, balance: text }, () => {
      toast.success("Saved");
      onDone();
    });
  };
  return (
    <form onSubmit={submit} className="flex flex-wrap items-center justify-end gap-2">
      {inSheet && <Eyebrow plain className="w-full">Balance the bank shows now (₹)</Eyebrow>}
      <MoneyInput aria-label={`${name} balance`} value={text} onChange={(e) => setText(e.target.value)} className={inSheet ? "min-w-0 flex-1" : "w-36"} />
      <Button type="submit" variant="solid" disabled={write.isPending || text.trim() === ""}>
        Save
      </Button>
      {write.error && <p role="alert" className="m-0 w-full text-body-sm text-accent-red">{write.error.message}</p>}
    </form>
  );
}
