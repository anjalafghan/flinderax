import { NetTransfer } from "../pots/NetTransfer";
// "Do this": what to do this pay period, most urgent first, each with the taps that tell joy it is
// done (the old ActionList). "I moved ₹X" releases "Savings to move" / "Card money to move" in the
// how line; every tap can be undone from its toast, except a take back's (the server has no undo).
import { useId, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import type { Action, LedgerAction, Plan } from "@/services/generated";
import { cn } from "@/utils/cn";
import { BillSheet } from "../cards/BillSheet";
import { inr } from "../format";
import { PartialTap, alreadyDoneParts, movedParts, undoMoves, useLedgerTap, type MoveMode, type TapPart } from "./api";

/** Severity in words for a screen reader, and a dot that is ink or quiet (no colour: S5 look). */
const SEVERITY: Record<string, { dot: string; label: string }> = {
  urgent: { dot: "bg-foreground", label: "Needs attention" },
  warn: { dot: "bg-foreground", label: "Worth a look" },
  info: { dot: "bg-muted-foreground", label: "Information" },
};

/** A 44 px tap target on the phone. */
const tapClass = cn(pillClass, "min-h-11");

/** The taps for one ledger line. */
function LedgerButtons({ ledger, offset }: { ledger: LedgerAction; offset?: number }) {
  const qc = useQueryClient();
  const tap = useLedgerTap(ledger);
  const isCard = ledger.kind === "card_bill";
  const isTakeBack = ledger.kind === "take_back";
  const undo = (ids: string[]) => ({
    label: "Undo",
    onClick: () => {
      // The undone moves must not be replayed by the next tap's key.
      tap.forget();
      void undoMoves(qc, ids).catch((e: Error) => toast.error(e.message));
    },
  });
  const send = (mode: MoveMode, parts: TapPart[], done: string) =>
    tap.submit(
      { mode, parts },
      (ids) => (ids.length > 0 ? toast.success(done, { action: undo(ids) }) : toast.success(done)),
      // Some moves landed before one failed: they can still be undone.
      (err) => {
        if (err instanceof PartialTap) toast.error(err.message, { action: undo(err.landed) });
      }
    );
  const busy = tap.isPending;
  const first = ledger.parts?.[0] ?? ledger;
  const keep = Math.min(offset ?? 0, first.amount_paise);
  // A card line's key is `<card id>:<due date>`: its bill opens from it (S6-R1).
  const [bill, setBill] = useState(false);
  const cardId = isCard ? ledger.key.split(":")[0] : undefined;
  return (
    <div className="flex flex-col gap-2 pl-[18px]">
      {bill && cardId && <BillSheet cardId={cardId} onClose={() => setBill(false)} />}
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
          Keep {inr(keep)} in reserve for this card
        </button>
      )}
      <details open={!offset}>
        <summary className="min-h-11 cursor-pointer py-3" hidden={!offset}>{offset ? "Other ways to cover this card" : "Actions"}</summary>
        <div className="flex flex-wrap gap-2">
          {ledger.amount_paise > 0 && (
            <button
              type="button"
              className={cn(tapClass, "border-primary bg-primary text-primary-foreground hover:bg-primary/90")}
              disabled={busy}
              onClick={() => send("moved", movedParts(ledger), `Recorded: you moved ${inr(ledger.amount_paise)}`)}
            >
              I moved {inr(ledger.amount_paise)}
            </button>
          )}
          {isCard && (
            <button
              type="button"
              className={tapClass}
              disabled={busy}
              onClick={() => send("already_covered", movedParts(ledger), "Recorded: already in the reserve")}
            >
              Already in the reserve
            </button>
          )}
          {cardId && (
            <button type="button" className={tapClass} onClick={() => setBill(true)}>
              See the bill
            </button>
          )}
          {!isCard && !isTakeBack && ledger.skippable_paise > 0 && (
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
          {!isCard && !isTakeBack && (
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
        {/* A partial tap says so once, in its toast (which carries the Undo). */}
      </details>
      {tap.error && !(tap.error instanceof PartialTap) && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {tap.error.message}
        </p>
      )}
    </div>
  );
}

function ActionRow({ action, offset }: { action: Action; offset?: number }) {
  const sev = SEVERITY[action.severity] ?? SEVERITY.info!;
  return (
    <li data-severity={action.severity} className="flex flex-col gap-3 py-3">
      <div className="flex items-start gap-3">
        <span aria-hidden className={cn("mt-[7px] h-1.5 w-1.5 shrink-0 rounded-pill", sev.dot)} />
        <span className="min-w-0 flex-1 break-words text-body-md text-foreground">{offset ? "Card coverage · "+inr(action.ledger!.amount_paise)+" before offset" : action.text}</span>
        <span className="sr-only">{sev.label}</span>
      </div>
      {action.ledger && <LedgerButtons ledger={action.ledger} offset={offset} />}
    </li>
  );
}

/** The engine's list, as it orders it: the first three, then "Show N more". Nothing when empty. */
export function DoThis({ plan }: { plan: Pick<Plan, "actions" | "date_transfer"> }) {
  const id = useId();
  const actions = plan.actions;
  const net = plan.date_transfer;
  const card = actions.find((a) => a.ledger?.kind === "card_bill");
  if (actions.length === 0) return net ? <div className="joy-summary"><NetTransfer net={net} review={false}/></div> : null;
  const first = actions.slice(0, 3);
  const rest = actions.slice(3);
  return (
    <Panel aria-labelledby={id} className="flex flex-col gap-2">
      {net && (
        <div className="joy-summary">
          <NetTransfer net={net} review={false} />
        </div>
      )}
      <SectionHead id={id} title="Do this" note={`${actions.length} ${actions.length === 1 ? "thing" : "things"}`} />
      <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {first.map((a, i) => (
          <ActionRow key={`${i}-${a.text}`} action={a} offset={a === card ? net?.keep_for_cards_paise : undefined} />
        ))}
        {rest.length > 0 && (
          <li className="pt-3">
            <details>
              <summary className="flex min-h-11 cursor-pointer list-none items-center text-label-sm text-foreground underline-offset-4 hover:underline [&::-webkit-details-marker]:hidden">
                Show {rest.length} more
              </summary>
              <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
                {rest.map((a, i) => (
                  <ActionRow key={`${i}-${a.text}`} action={a} offset={a === card ? net?.keep_for_cards_paise : undefined} />
                ))}
              </ul>
            </details>
          </li>
        )}
      </ul>
    </Panel>
  );
}
