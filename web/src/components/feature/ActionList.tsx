import { Link } from "react-router-dom";

import type {
  DashboardSummary,
  LedgerAction,
  MoveMode,
} from "@/services/types";
import { movesApi } from "@/services/api";
import { keys, usePlannerMutation } from "@/hooks/usePlanner";
import { SectionHead, pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { formatINR } from "@/utils/money";

/** The click that tells the app what you did in your bank. */
function LedgerButtons({ ledger }: { ledger: LedgerAction }) {
  // A card's line can cover its bill and its spends since: one ledger row per key, oldest first.
  const recordAll = async ({ mode, amount }: { mode: MoveMode; amount: number }) => {
    const parts =
      ledger.parts?.length && amount === ledger.amount_paise
        ? ledger.parts
        : [{ key: ledger.key, amount_paise: amount }];
    for (const part of parts) {
      await movesApi.record({
        kind: ledger.kind,
        key: part.key,
        amount_paise: part.amount_paise,
        mode,
        from_account_id: ledger.from_account_id,
        to_account_id: ledger.to_account_id,
      });
    }
  };
  const record = usePlannerMutation(
    recordAll,
    [keys.moves, keys.accounts, keys.transfers],
    {
      success: "Recorded",
    },
  );
  const send = (mode: MoveMode, amount: number) => record.mutate({ mode, amount });
  const busy = record.isPending;
  const isCard = ledger.kind === "card_bill";
  const quiet = cn(pillClass, "border-separator");
  return (
    <div className="mt-3 flex flex-wrap gap-2 pl-[22px]">
      {ledger.amount_paise > 0 && (
        <button type="button" className={cn(pillClass, "border-primary bg-primary text-primary-foreground hover:bg-primary/90")} disabled={busy} onClick={() => send("moved", ledger.amount_paise)}
        >
          I moved {formatINR(ledger.amount_paise)}
        </button>
      )}
      {isCard && (
        <button type="button" className={quiet} disabled={busy} onClick={() => send("already_covered", ledger.amount_paise)}
        >
          Already in the reserve
        </button>
      )}
      {!isCard && ledger.skippable_paise > 0 && (
        <button type="button" className={quiet} disabled={busy} onClick={() => send("skipped", ledger.skippable_paise)}
        >
          Skip {formatINR(ledger.skippable_paise)} this month
        </button>
      )}
      {!isCard && (
        <button type="button" className={quiet} disabled={busy} onClick={() =>
            send(
              "already_covered",
              ledger.amount_paise + ledger.skippable_paise,
            )
          }
        >
          Already done
        </button>
      )}
    </div>
  );
}

type Severity = DashboardSummary["actions"][number]["severity"];

const SEVERITY: Record<Severity, { dot: string; label: string }> = {
  urgent: { dot: "bg-accent-red", label: "Needs attention" },
  warn: { dot: "bg-accent-amber", label: "Worth a look" },
  info: { dot: "bg-muted-foreground/70", label: "Information" },
};

/**
 * What to do this pay period, most urgent first: each thing in a sentence, with the taps that tell
 * joy it is done. Hidden when there is nothing; the morning brief then says so.
 */
export function ActionList({
  actions,
}: {
  actions: DashboardSummary["actions"];
}) {
  if (actions.length === 0) return null;
  const visibleActions = actions.slice(0, 3);
  const remainingActions = actions.slice(3);
  const rows = (items: typeof actions) => items.map((a) => (
    <li key={a.text} data-severity={a.severity} className="block py-3">
      <div className="flex items-start gap-3">
        <span aria-hidden className={`mt-[7px] h-1.5 w-1.5 shrink-0 rounded-pill ${SEVERITY[a.severity].dot}`} />
        <span className="min-w-0 flex-1 text-body-md">{a.text}</span>
        <span className="sr-only">{SEVERITY[a.severity].label}</span>
      </div>
      {a.ledger && <LedgerButtons ledger={a.ledger} />}
      {!a.ledger && /\bfloor\b/i.test(a.text) && (
        <div className="mt-2 pl-[22px]">
          <Link to="/account#floor" viewTransition className={pillClass}>
            Review floor
          </Link>
        </div>
      )}
    </li>
  ));

  return (
    <section aria-labelledby="do-this-h" className="flex flex-col gap-2 rounded-card border border-separator bg-card p-4 md:p-6">
      <SectionHead
        id="do-this-h"
        title="Do this"
        note={`${actions.length} ${actions.length === 1 ? "thing" : "things"}`}
      />
      <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {rows(visibleActions)}
        {remainingActions.length > 0 && (
          <li className="block pt-3">
            <details>
              <summary className="cursor-pointer list-none text-label-sm text-foreground underline-offset-4 marker:hidden hover:underline [&::-webkit-details-marker]:hidden">
                Show {remainingActions.length} more
              </summary>
              <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">{rows(remainingActions)}</ul>
            </details>
          </li>
        )}
      </ul>
    </section>
  );
}
