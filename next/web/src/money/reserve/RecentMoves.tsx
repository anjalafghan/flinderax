import { useState } from "react";

import { Chip, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import type { MoveRow } from "@/services/generated";
import { useMoves } from "../api";
import { inr, shortDate } from "../format";
import { useAutoPostings, useUndoMove } from "./api";

const MODE: Record<string, string> = { moved: "Moved", already_covered: "Already there", skipped: "Skipped" };
const KIND: Record<string, string> = { allocation: "Savings move", card_bill: "Card bill", take_back: "Taken back" };

function MoveItem({ m }: { m: MoveRow }) {
  const undo = useUndoMove();
  return (
    <li className="flex items-center justify-between gap-3 py-3">
      <div className="flex min-w-0 flex-col gap-1">
        <span className="flex flex-wrap items-center gap-2">
          <Chip>{MODE[m.mode] ?? m.mode}</Chip>
          <span className="font-mono text-body-md tabular-nums text-foreground">{inr(m.amount_paise)}</span>
        </span>
        <span className="text-body-sm text-muted-foreground">
          <span>{KIND[m.kind] ?? m.kind}</span> · {shortDate(m.created_at.slice(0, 10))}
        </span>
        {undo.error && <span className="text-body-sm text-accent-red">{undo.error.message}</span>}
      </div>
      {m.can_undo && (
        <button
          type="button"
          className={pillClass}
          disabled={undo.isPending}
          aria-label={`Undo ${inr(m.amount_paise)} (balances go back too)`}
          onClick={() => undo.submit({ move_id: m.move_id })}
        >
          Undo
        </button>
      )}
    </li>
  );
}

/** Your recorded moves (undo where the server allows) and the balance changes the app made itself. */
export function RecentMoves() {
  const moves = useMoves();
  const auto = useAutoPostings();
  const [all, setAll] = useState(false);
  const list = moves.data ?? [];
  const autoItems = auto.data?.enabled ? auto.data.items : [];
  if (list.length === 0 && autoItems.length === 0) return null;
  return (
    <Panel aria-labelledby="recent-moves-h" className="flex flex-col gap-3">
      <SectionHead id="recent-moves-h" title="Recent moves" />
      {list.length > 0 && (
        <>
          <ul aria-label="What you've recorded" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {(all ? list : list.slice(0, 6)).map((m) => (
              <MoveItem key={m.move_id} m={m} />
            ))}
          </ul>
          {list.length > 6 && (
            <div>
              <button type="button" className={pillClass} onClick={() => setAll(!all)}>
                {all ? "Show fewer" : `Show all ${list.length}`}
              </button>
            </div>
          )}
        </>
      )}
      {autoItems.length > 0 && (
        <div className="flex flex-col gap-1">
          <h3 className="m-0 text-label-sm uppercase tracking-wider text-muted-foreground">Updated by the app</h3>
          <p className="m-0 text-body-sm text-muted-foreground">Pay and fixed payments are added to balances on their dates. Turn this off in Pay and settings.</p>
          <ul aria-label="Balances the app updated" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {autoItems.map((p, i) => (
              <li key={`${p.occurs_on}-${p.label}-${i}`} className="flex items-center justify-between gap-3 py-3">
                <div className="flex min-w-0 flex-col gap-0.5">
                  <span className="truncate text-body-md text-foreground">{p.label}</span>
                  <span className="text-body-sm text-muted-foreground">{`${shortDate(p.occurs_on)} · ${p.account_name}`}</span>
                </div>
                <span className="shrink-0 font-mono text-body-md tabular-nums text-foreground">
                  {p.amount_paise >= 0 ? `+${inr(p.amount_paise)}` : `−${inr(-p.amount_paise)}`}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </Panel>
  );
}
