import { ChevronDown } from "lucide-react";
import { useId, useState } from "react";

import { Panel, pillClass } from "@/components/ui/panel";
import type { GapRecovery, GoalFunding } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr, monthAndYear } from "../format";
import { thenText } from "./funded";

/** Under a goal partly promised elsewhere: "₹23,427.28 more is promised to it but isn't in the bank yet." */
export function AwaitingLine({ f }: { f: GoalFunding }) {
  if (f.awaiting_paise <= 0) return null;
  return <p className="m-0 text-body-sm text-muted-foreground">{inr(f.awaiting_paise)} more is promised to it but isn't in the bank yet.</p>;
}

/** "All saved by Jan 2028, in time for Mar 2028.": said until it is all saved. */
export function ForecastLine({ f }: { f: GoalFunding }) {
  const { outlook, text } = f.forecast;
  if (outlook === "done") return null;
  return <p className={`m-0 text-body-sm ${outlook === "late" ? "text-foreground" : "text-muted-foreground"}`}>{text}</p>;
}

function Row({ label, value }: { label: string; value: number }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-1.5">
      <dt className="text-body-sm text-muted-foreground">{label}</dt>
      <dd className="m-0 font-mono text-body-sm tabular-nums text-foreground">{inr(value)}</dd>
    </div>
  );
}

/** One account holding less than it promises: said in two lines, the ways it closes behind a tap. */
function Gap({ r }: { r: GapRecovery }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const reduce = r.reduce.map((x) => `${x.name} by ${inr(x.paise)}`).join(" and ");
  return (
    <Panel as="div" className="flex flex-col gap-3">
      <div className="flex flex-col gap-1">
        <h3 className="m-0 text-card-title text-foreground">
          {r.name} promises {inr(r.transfer_paise)} more than it holds
        </h3>
        <p className="m-0 text-body-md text-muted-foreground">
          {r.from_savings_by ? `If you make each month's savings move, it catches up by ${monthAndYear(r.from_savings_by)}.` : "Monthly savings won't close it on their own."}
        </p>
      </div>
      <button type="button" className={cn(pillClass, "self-start md:min-h-11")} aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        Ways to close it
        <ChevronDown aria-hidden size={16} className={open ? "rotate-180" : undefined} />
      </button>
      <div id={id} hidden={!open} className="flex flex-col gap-3 [&[hidden]]:hidden">
        <dl className="m-0 divide-y divide-separator">
          <Row label="In the account" value={r.balance_paise} />
          <Row label="Promised to cards, bills and goals" value={r.allocated_paise} />
          <Row label="Not there yet" value={r.transfer_paise} />
        </dl>
        <p className="m-0 text-body-sm text-foreground">
          Cards and bills are paid first, then the emergency fund, then planned spending, then other safety money, so what is missing falls on the last of these.
        </p>
        <ul aria-label={`Ways to close ${r.name}'s gap`} className="m-0 flex list-none flex-col gap-2 p-0 text-body-sm">
          <li>
            <span className="text-foreground">Wait. </span>
            <span className="text-muted-foreground">
              {r.from_savings_by
                ? `The savings your goals don't take close it by ${monthAndYear(r.from_savings_by)}, if you make the monthly move.`
                : "Monthly savings won't close it on their own."}
            </span>
          </li>
          <li>
            <span className="text-foreground">Move {inr(r.transfer_paise)} in from another account, </span>
            <span className="text-muted-foreground">only if you really have it.{thenText(r, (i) => i.after_transfer)}</span>
          </li>
          {reduce && (
            <li>
              <span className="text-foreground">Or lower {reduce} </span>
              <span className="text-muted-foreground">
                to what is really there: on the goal, Put money in with a minus amount.{thenText(r, (i) => i.after_reduce)}
              </span>
            </li>
          )}
        </ul>
        <p className="m-0 text-body-sm text-muted-foreground">Joy never moves money or lowers a goal by itself.</p>
      </div>
    </Panel>
  );
}

/** Every account whose promises are not all backed by cash (nothing when they are). */
export function FundingGaps({ recovery }: { recovery: GapRecovery[] }) {
  if (recovery.length === 0) return null;
  return (
    <section aria-label="Not in the bank yet" className="flex flex-col gap-3">
      {recovery.map((r) => (
        <Gap key={r.account_id} r={r} />
      ))}
    </section>
  );
}
