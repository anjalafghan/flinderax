import { statementDifference } from "../cards/statement";
import { NetTransfer } from "../pots/NetTransfer";
import { ChevronRight } from "lucide-react";
import { Link } from "react-router-dom";
import { Sheet } from "@/components/ui/sheet";
import { useId, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import type { Action, CardOut, LedgerAction, Plan } from "@/services/generated";
import { cn } from "@/utils/cn";
import { BillSheet } from "../cards/BillSheet";
import { inr, shortDate } from "../format";
import { PartialTap, alreadyDoneParts, movedParts, undoMoves, useLedgerTap, type MoveMode, type TapPart } from "./api";

const SEVERITY: Record<string, string> = { urgent: "Needs attention", warn: "Worth a look", info: "Information" };

/** A 44 px tap target on the phone. */
const tapClass = cn(pillClass, "max-w-full py-2 text-body-sm font-semibold md:min-h-11");

/** The taps for one ledger line. */
type ActionPlan = Pick<Plan, "actions" | "date_transfer" | "accounts" | "cards" | "in_hand" | "daily" | "pay_waiting_text">;

function LedgerActionRow({ ledger, offset, plan, card }: {
  ledger: LedgerAction;
  offset?: number;
  plan: ActionPlan;
  card: CardOut | undefined;
}) {
  const qc = useQueryClient();
  const tap = useLedgerTap(ledger);
  const isCard = ledger.kind === "card_bill";
  const isTakeBack = ledger.kind === "take_back";
  const undo = (ids: string[]) => ({
    label: "Undo",
    onClick: () => {
      // The undone moves must not be replayed by the next tap's key.
      tap.forget();
      void undoMoves(qc, ids).then(
        () => toast.success(isCard ? "Entry removed. Bank transfers still count." : "Entry removed"),
        (e: Error) => toast.error(e.message),
      );
    },
  });
  const [record, setRecord] = useState(false);
  const send = (mode: MoveMode, parts: TapPart[], done: string) =>
    tap.submit(
      { mode, parts },
      (ids) => {
        setRecord(false);
        if (ids.length > 0) toast.success(done, { action: undo(ids) });
        else toast.success(done);
      },
      // Some moves landed before one failed: they can still be undone.
      (err) => {
        if (err instanceof PartialTap) {
          setRecord(false);
          toast.error(err.message, { action: undo(err.landed) });
        }
      }
    );
  const busy = tap.isPending;
  const first = ledger.parts?.[0] ?? ledger;
  const partial = isCard && plan.daily?.card_gap_paise ? Math.min(plan.daily.ready_paise, first.amount_paise) : 0;
  const keep = Math.min(offset ?? 0, first.amount_paise);
  const [bill, setBill] = useState(false);
  const from = plan.accounts.find((a) => a.account_id === ledger.from_account_id)?.name ?? "your spending account";
  const to = plan.accounts.find((a) => a.account_id === ledger.to_account_id)?.name ?? "the reserve";
  const amount = inr(ledger.amount_paise);
  const error = tap.error && !(tap.error instanceof PartialTap) && (
    <p role="alert" className="text-body-sm text-accent-red">{tap.error.message}</p>
  );
  return (
    <div className="flex flex-col gap-2">
      {card && <CardTask card={card} ledger={ledger} from={from} to={to} plan={plan} />}
      {bill && card && <BillSheet ledger={ledger} home={to} card={card} onClose={() => setBill(false)} />}
      {keep > 0 && (
        <button
          type="button"
          className={tapClass}
          disabled={busy}
          onClick={() =>
            tap.submit({ mode: "already_covered", dateOffset: true, parts: [{ key: first.key, amount_paise: keep }] }, (ids) =>
              toast.success("Kept " + inr(keep) + " for this card. No bank transfer recorded.", { action: undo(ids) })
            )
          }
        >
          Keep {inr(keep)} in {to}
        </button>
      )}
      {isCard ? (
        <>
          <div className="flex flex-wrap gap-2">
            {card && <button type="button" className={cn(tapClass, "flex-auto sm:flex-none")} onClick={() => setBill(true)}>
              See the bill
            </button>}
            <button type="button" className={cn(tapClass, "flex-auto sm:flex-none")} onClick={() => setRecord(true)}>
              Already set aside?
            </button>
          </div>
          {record && (
            <Sheet title={`${card?.name ?? "Card"} · ${amount}`} onClose={() => setRecord(false)}>
              <p className="text-body-md">Joy records what you did. You still pay the bill in your bank.</p>
              {partial > 0 && partial < ledger.amount_paise && (
                <button type="button" className={tapClass} disabled={busy}
                  onClick={() => send("moved", [{key: first.key, amount_paise: partial}], `Recorded a transfer of ${inr(partial)}`)}>
                  I moved {inr(partial)} from {from} to {to}
                </button>
              )}
              <button type="button" className={cn(tapClass, "flex-col gap-0.5")} disabled={busy}
                onClick={() => send("moved", movedParts(ledger), `Recorded a transfer of ${amount}`)}>
                <span>{plan.daily?.card_gap_paise ? "I already moved the full " : "I moved "}{amount}</span>
                <span className="font-normal">{from} → {to}</span>
              </button>
              <button type="button" className={tapClass} disabled={busy}
                onClick={() => send("already_covered", movedParts(ledger), `Set aside ${amount} in ${to}`)}>
                It was already in {to}
              </button>
              {error}
            </Sheet>
          )}
        </>
      ) : (
        <div className="flex flex-wrap gap-2">
          {ledger.amount_paise > 0 && (
            <button type="button" className={tapClass} disabled={busy}
              onClick={() => send("moved", movedParts(ledger), `Recorded a transfer of ${amount}`)}>
              I moved {amount}
            </button>
          )}
          {!isTakeBack && ledger.skippable_paise > 0 && (
            <button
              type="button"
              className={tapClass}
              disabled={busy}
              onClick={() =>
                send("skipped", [{ key: ledger.key, amount_paise: ledger.skippable_paise }], `Skipped ${inr(ledger.skippable_paise)} this month`)
              }
            >
              Skip {inr(ledger.skippable_paise)} this month
            </button>
          )}
          {!isTakeBack && (
            <button
              type="button"
              className={tapClass}
              disabled={busy}
              onClick={() => send("already_covered", alreadyDoneParts(ledger), "Recorded: already done")}
            >
              Already done
            </button>
          )}
        </div>
      )}
      {!record && error}
    </div>
  );
}

function CardTask({ card, ledger, from, to, plan }: {
  card: CardOut; ledger: LedgerAction; from: string; to: string; plan: ActionPlan;
}) {
  const difference = statementDifference(card);
  const current = card.bill_split?.to_move_paise ?? 0;
  const due = current ? card.due_date : card.next_due_date;
  const short = plan.daily ? plan.daily.card_gap_paise > 0 : plan.in_hand.short_paise > 0;
  return (
    <>
      <div className="flex flex-wrap items-baseline justify-between gap-x-2">
        <h3 className="text-card-title">{card.name}</h3>
        <span className="text-body-sm text-muted-foreground">
          {current ? (card.evidence?.projected_due ? "Projected bill" : "Current bill") : "Next bill"}{due && ` · Due ${shortDate(due)}`}
        </span>
      </div>
      <div>
        <strong className="font-metric text-section-title tabular-nums">{inr(ledger.amount_paise)}</strong> to set aside
        {ledger.parts?.map((part) => (
          <div key={part.key} className="flex justify-between text-body-sm text-muted-foreground">
            <span>{part.key === ledger.key ? "Current bill" : "Next bill"}</span>{inr(part.amount_paise)}
          </div>
        ))}
      </div>
      {difference > 0 && <p className="text-body-sm text-accent-amber">Check statement · {inr(difference)} difference</p>}
      {!plan.date_transfer && (short ? (
        <p>{plan.daily ? "The full transfer would leave too little for other commitments." : `${from} is short. Check if this is already set aside in ${to}.`}</p>
      ) : (
        <p className="text-body-md">Transfer in your bank · {from} → {to}</p>
      ))}
    </>
  );
}

function ActionRow({ action, offset, plan }: { action: Action; offset?: number; plan: ActionPlan }) {
  // Pay on its way needs nothing done here.
  const waiting = action.text === plan.pay_waiting_text;
  const sev = SEVERITY[action.severity] ?? SEVERITY.info!;
  const { ledger, fixed_top_up: topUp } = action;
  const cardId = ledger?.kind === "card_bill" ? ledger.key.split(":")[0] : undefined;
  const card = cardId ? plan.cards.find((c) => c.card_id === cardId) : undefined;
  return (
    <li data-severity={action.severity} className="flex min-w-0 flex-col gap-2 py-4 last:pb-0 text-body-md break-words">
      <span className="sr-only">{sev}</span>
      {topUp ? (
        <>
          <div className="flex flex-wrap items-baseline justify-between gap-x-2">
            <h3 className="text-card-title">Fixed payments</h3>
            <span className="text-body-sm text-muted-foreground">Before {shortDate(topUp.before)}</span>
          </div>
          <div><strong className="font-metric text-section-title tabular-nums text-accent-red">{inr(topUp.amount_paise)} short</strong> · {inr(topUp.payments_paise)} due</div>
          <Link className="flex min-h-11 items-center justify-between gap-2 rounded-input bg-raised px-3 py-2" to="/money/accounts">
            <span>Check balances before you transfer<br />{topUp.from} → {topUp.to}</span>
            <ChevronRight size={16} aria-hidden className="shrink-0" />
          </Link>
        </>
      ) : !card && <div>{action.text}</div>}
      {!ledger && !topUp && !waiting && (
        <Link className={cn(tapClass, "self-start")} to="/money/goals">
          See ways to close it
        </Link>
      )}
      {ledger && <LedgerActionRow card={card} ledger={ledger} offset={offset} plan={plan} />}
    </li>
  );
}

/** Show the fixed-payment shortfall before asking about card transfers. */
export function DoThis({ plan }: { plan: ActionPlan }) {
  const id = useId();
  const actions = [...plan.actions].sort((a, b) => Number(!!b.fixed_top_up) - Number(!!a.fixed_top_up));
  const net = plan.date_transfer;
  const card = actions.find((a) => a.ledger?.kind === "card_bill");
  if (!actions.length && !net) return null;
  const rows = (items: Action[]) => items.map((a, i) => (
    <ActionRow key={`${i}-${a.text}`} plan={plan} action={a} offset={a === card ? net?.keep_for_cards_paise : undefined} />
  ));
  return (
    <Panel id="transfers" aria-labelledby={id} className="scroll-mt-24">
      <SectionHead id={id} title="Next steps" note={actions.length ? `${actions.length} to review` : undefined} />
      {net && <div className="joy-summary mt-3"><NetTransfer net={net} review={false} /></div>}
      <ul className="divide-y divide-separator md:grid md:grid-cols-2 md:gap-x-6 md:divide-y-0 md:[&>li:only-child]:col-span-2">
        {rows(actions.slice(0, 3))}
        {actions.length > 3 && (
          <li className="md:col-span-2">
            <details>
              <summary className="min-h-11 cursor-pointer pt-3 text-body-md">Show {actions.length - 3} more</summary>
              <ul className="divide-y divide-separator">{rows(actions.slice(3))}</ul>
            </details>
          </li>
        )}
      </ul>
    </Panel>
  );
}
