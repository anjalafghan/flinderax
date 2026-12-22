import { useState } from "react";

import { Panel, pillClass } from "@/components/ui/panel";
import type { SoonState } from "@/services/generated";
import { cn } from "@/utils/cn";
import { dayWords, inr } from "../format";
import { useSoonBills } from "./api";

const SAYS: Record<SoonState, string> = { unseen: "Not seen leaving yet", overdue: "Past its due date", today: "Due today", upcoming: "" };
/** How many show before "Show more". */
const FIRST = 3;

/** What leaves next, above the payments that have: greyed, because the money is still there. */
export function SoonBills() {
  const bills = useSoonBills().data;
  const [all, setAll] = useState(false);
  if (!Array.isArray(bills) || bills.length === 0) return null;
  const shown = all ? bills : bills.slice(0, FIRST);
  return (
    <Panel aria-labelledby="soon-h" className="border-dashed py-2 md:py-3">
      <h2 id="soon-h" className="m-0 py-1 text-label-sm text-muted-foreground">
        Coming up
      </h2>
      <ul className="m-0 list-none p-0">
        {shown.map((b, i) => {
          const late = b.state === "unseen" || b.state === "overdue";
          return (
            <li key={`${b.date}-${b.label}-${i}`} className="flex min-h-11 items-center justify-between gap-3 border-t border-separator py-1.5 text-muted-foreground">
              <span className="flex min-w-0 flex-col">
                <span className="truncate text-label-md">{b.label}</span>
                <span className="text-body-sm">
                  {dayWords(b.date)}
                  {SAYS[b.state] && <span className={cn(late && "text-accent-amber")}> · {SAYS[b.state]}</span>}
                </span>
              </span>
              <span className="shrink-0 font-mono text-metric-md tabular-nums">{inr(b.amount_paise)}</span>
            </li>
          );
        })}
      </ul>
      {bills.length > FIRST && (
        <button type="button" className={cn(pillClass, "my-2")} aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show ${bills.length - FIRST} more`}
        </button>
      )}
    </Panel>
  );
}
