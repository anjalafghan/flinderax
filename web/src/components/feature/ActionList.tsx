import { CheckCircle2 } from "lucide-react";
import { Link } from "react-router-dom";

import type {
  DashboardSummary,
  LedgerAction,
  MoveMode,
} from "@/services/types";
import { movesApi } from "@/services/api";
import { keys, usePlannerMutation } from "@/hooks/usePlanner";
import { Button } from "@/components/ui/button";
import { buttonClass } from "@/components/ui/button-class";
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
  return (
    <div className="mt-3 flex flex-wrap gap-2 pl-[26px]">
      {ledger.amount_paise > 0 && (
        <Button
          size="sm"
          disabled={busy}
          onClick={() => send("moved", ledger.amount_paise)}
        >
          I moved {formatINR(ledger.amount_paise)}
        </Button>
      )}
      {isCard && (
        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={() => send("already_covered", ledger.amount_paise)}
        >
          Already in the reserve
        </Button>
      )}
      {!isCard && ledger.skippable_paise > 0 && (
        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={() => send("skipped", ledger.skippable_paise)}
        >
          Skip {formatINR(ledger.skippable_paise)} this month
        </Button>
      )}
      {!isCard && (
        <Button
          size="sm"
          variant="ghost"
          disabled={busy}
          onClick={() =>
            send(
              "already_covered",
              ledger.amount_paise + ledger.skippable_paise,
            )
          }
        >
          Already done
        </Button>
      )}
    </div>
  );
}

type Severity = DashboardSummary["actions"][number]["severity"];

const SEVERITY: Record<Severity, { dot: string; label: string }> = {
  urgent: { dot: "bg-over", label: "Needs attention" },
  warn: { dot: "bg-warn", label: "Worth a look" },
  info: { dot: "bg-muted-foreground/70", label: "Information" },
};

export function ActionList({
  actions,
}: {
  actions: DashboardSummary["actions"];
}) {
  const visibleActions = actions.slice(0, 3);
  const remainingActions = actions.slice(3);
  const rows = (items: typeof actions) => items.map((a) => (
    <li
      key={a.text}
      data-severity={a.severity}
      className="ledger-row relative block px-4 py-3.5 md:px-5"
    >
      <div className="flex items-start gap-4">
        <span
          aria-hidden
          className={`mt-2 h-2 w-2 shrink-0 rounded-full ${SEVERITY[a.severity].dot}`}
        />
        <span className="min-w-0 flex-1 text-[17px] leading-[22px] md:text-[15px] md:leading-5">{a.text}</span>
        <span className="sr-only">
          {SEVERITY[a.severity].label}
        </span>
      </div>
      {a.ledger && <LedgerButtons ledger={a.ledger} />}
      {!a.ledger && /\bfloor\b/i.test(a.text) && (
        <div className="mt-2 pl-6">
          <Link
            to="/account#floor"
            viewTransition
            className={buttonClass({ variant: "secondary", size: "sm" })}
          >
            Review floor
          </Link>
        </div>
      )}
    </li>
  ));

  return (
    <section aria-labelledby="do-this-h">
      <div className="flex items-baseline justify-between gap-4">
        <h2 id="do-this-h" className="section-head">
          Do this
        </h2>
        {actions.length > 1 && (
          <span className="section-head !font-normal text-muted-foreground">{actions.length} things</span>
        )}
      </div>
      {actions.length === 0 ? (
        <p className="glass m-0 flex items-center gap-2.5 rounded-2xl px-4 py-3.5 text-[17px] text-muted-foreground md:px-5 md:text-[15px]">
          <CheckCircle2 className="h-[18px] w-[18px] shrink-0 text-tint" aria-hidden />
          Nothing to move. You're sorted.
        </p>
      ) : (
        <ul className="glass m-0 list-none overflow-hidden rounded-2xl p-0">
          {rows(visibleActions)}
          {remainingActions.length > 0 && (
            <li className="ledger-row block">
              <details>
                <summary className="flex min-h-12 cursor-pointer list-none items-center px-4 text-[15px] font-medium text-tint marker:hidden md:px-5 [&::-webkit-details-marker]:hidden">
                  Show {remainingActions.length} more
                </summary>
                <ul className="m-0 list-none p-0">{rows(remainingActions)}</ul>
              </details>
            </li>
          )}
        </ul>
      )}
    </section>
  );
}
