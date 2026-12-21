import { Link } from "react-router-dom";

import { Eyebrow, Panel } from "@/components/ui/panel";
import type { SavingsOut } from "@/services/generated";
import { inr } from "../format";
import { backText, monthShort, refillText } from "./words";

/** The savings dip and how it fills back, month by month; absent when there is no gap and no dip. */
export function SavingsDip({ savings, accountName }: { savings: SavingsOut; accountName: string }) {
  if (savings.gap_paise <= 0 && savings.dipped_paise <= 0) return null;
  const when = refillText(savings);
  const back = backText(savings);
  const to = savings.account_id ? `/money/accounts#account-${savings.account_id}` : "/money/accounts";
  return (
    <Panel aria-labelledby="dip-h" className="surface-enter flex flex-col gap-2">
      <Eyebrow>Savings</Eyebrow>
      <h2 id="dip-h" className="m-0 text-card-title text-foreground">
        {savings.dipped_paise > 0
          ? `${inr(savings.dipped_paise)} taken from your goals`
          : savings.short_paise > 0
            ? `${accountName} is ${inr(savings.short_paise)} short`
            : back}
      </h2>
      {savings.short_paise > 0 && savings.dipped_paise > 0 && (
        <Link to={to} viewTransition className="inline-flex min-h-11 items-center text-body-md font-semibold text-accent-red underline-offset-2 hover:underline">
          {accountName} is {inr(savings.short_paise)} short
        </Link>
      )}
      {savings.refill.length > 0 && (
        <ul aria-label="Refill plan" className="m-0 flex list-none flex-col gap-1 p-0">
          {savings.refill.map((r) => (
            <li key={r.month} className="font-mono text-body-md tabular-nums text-foreground">{`${monthShort(r.month)} ${inr(r.paise)}`}</li>
          ))}
        </ul>
      )}
      {back && (savings.dipped_paise > 0 || savings.short_paise > 0) && <p className="m-0 text-body-md text-muted-foreground">{back}</p>}
      {savings.back_on_track_by === null && savings.no_refill_paise > 0 ? (
        // No pace to refill at: a date on a goal sets one, and Goals is where it is given (T1-c6).
        <Link to="/money/goals" viewTransition className="inline-flex min-h-11 items-center text-body-md text-muted-foreground underline decoration-separator underline-offset-4 first-letter:uppercase hover:decoration-foreground">
          {when}
          {savings.no_refill_goal ? ` (give ${savings.no_refill_goal} a date in Goals to set one)` : ""}
        </Link>
      ) : (
        when && <p className="m-0 text-body-md text-muted-foreground first-letter:uppercase">{when}</p>
      )}
    </Panel>
  );
}
