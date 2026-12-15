import { Link } from "react-router-dom";

import { Eyebrow, Panel } from "@/components/ui/panel";
import type { SavingsOut } from "@/services/generated";
import { inr } from "../format";
import { monthShort, refillText } from "./words";

/** The savings dip and how it fills back, month by month; absent when there is no gap and no dip. */
export function SavingsDip({ savings, accountName }: { savings: SavingsOut; accountName: string }) {
  if (savings.gap_paise <= 0 && savings.dipped_paise <= 0) return null;
  const when = refillText(savings);
  const to = savings.account_id ? `/money#account-${savings.account_id}` : "/money";
  return (
    <Panel aria-labelledby="dip-h" className="surface-enter flex flex-col gap-2">
      <Eyebrow>Savings</Eyebrow>
      <h2 id="dip-h" className="m-0 text-card-title text-foreground">
        {savings.dipped_paise > 0 ? `${inr(savings.dipped_paise)} taken from your goals` : `${accountName} is ${inr(savings.gap_paise)} short`}
      </h2>
      {savings.gap_paise > 0 && savings.dipped_paise > 0 && (
        <Link to={to} viewTransition className="inline-flex min-h-11 items-center text-body-md font-semibold text-accent-red underline-offset-2 hover:underline">
          {accountName} is {inr(savings.gap_paise)} short
        </Link>
      )}
      {savings.refill.length > 0 && (
        <ul aria-label="Refill plan" className="m-0 flex list-none flex-col gap-1 p-0">
          {savings.refill.map((r) => (
            <li key={r.month} className="font-mono text-body-md tabular-nums text-foreground">{`${monthShort(r.month)} ${inr(r.paise)}`}</li>
          ))}
        </ul>
      )}
      {when &&
        (savings.back_on_track_by ? (
          <p className="m-0 text-body-md text-muted-foreground first-letter:uppercase">{when}</p>
        ) : (
          // No pace to refill at: a date on a goal sets one, and Goals is where it is given (T1-c6).
          <Link to="/money/goals" viewTransition className="inline-flex min-h-11 items-center text-body-md text-muted-foreground underline underline-offset-4 first-letter:uppercase">
            {when}
            {savings.no_refill_goal ? ` (give ${savings.no_refill_goal} a date in Goals to set one)` : ""}
          </Link>
        ))}
    </Panel>
  );
}
