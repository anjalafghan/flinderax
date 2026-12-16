import { Link } from "react-router-dom";

import type { Pots } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr } from "../format";
import { backText, needsText, refillText, savingsText } from "./words";

const link =
  "inline-flex min-h-11 items-center text-foreground underline decoration-separator underline-offset-4 transition-colors duration-180 ease-state hover:decoration-foreground";

/** "Needs ₹3,000 left · Savings ₹6,839 short, back on track by March": each part goes to its details. */
export function PotsLine({ pots }: { pots: Pots }) {
  const at = pots.savings.account_id;
  const short = pots.savings.short_paise > 0;
  const back = backText(pots.savings);
  // Short with no pace to refill at: "no refill set yet" is its own link, to Goals where a date sets one.
  const noPace = short && pots.savings.back_on_track_by === null && pots.savings.no_refill_paise > 0;
  return (
    <p aria-label="Needs and Savings" className="m-0 flex flex-wrap items-center gap-x-2 text-body-md">
      <Link to="/money/fixed" viewTransition className={link}>
        {needsText(pots.needs.left_paise)}
      </Link>
      <span aria-hidden className="text-muted-foreground">
        ·
      </span>
      <Link to={at ? `/money/accounts#account-${at}` : "/money/accounts"} viewTransition className={cn(link, short && "text-accent-red")}>
        {noPace ? `Savings ${inr(pots.savings.short_paise)} short` : savingsText(pots.savings)}
      </Link>
      {noPace && (
        <>
          <span aria-hidden className="text-muted-foreground">
            ,
          </span>
          <Link to="/money/goals" viewTransition className={link}>
            {refillText(pots.savings)}
          </Link>
        </>
      )}
      {back && <span className="basis-full text-body-md text-muted-foreground">{back}</span>}
    </p>
  );
}
