import { Link } from "react-router-dom";

import type { Pots } from "@/services/generated";
import { cn } from "@/utils/cn";
import { backText, needsText, savingsText } from "./words";

const link =
  "inline-flex min-h-11 items-center text-foreground underline decoration-separator underline-offset-4 transition-colors duration-180 ease-state hover:decoration-foreground";

/** "Needs ₹3,000 left · Savings ₹6,839 short, back on track by March": each part goes to its details. */
export function PotsLine({ pots }: { pots: Pots }) {
  const at = pots.savings.account_id;
  const short = pots.savings.short_paise > 0;
  const back = backText(pots.savings);
  return (
    <p aria-label="Needs and Savings" className="m-0 flex flex-wrap items-center gap-x-2 text-body-md">
      <Link to="/money/fixed" viewTransition className={link}>
        {needsText(pots.needs.left_paise)}
      </Link>
      <span aria-hidden className="text-muted-foreground">
        ·
      </span>
      <Link to={at ? `/money#account-${at}` : "/money"} viewTransition className={cn(link, short && "text-accent-red")}>
        {savingsText(pots.savings)}
      </Link>
      {back && <span className="basis-full text-body-md text-muted-foreground">{back}</span>}
    </p>
  );
}
