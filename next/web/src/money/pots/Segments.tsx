import { useState } from "react";

import { PillLink } from "@/components/ui/panel";
import type { FixedBox, Plan } from "@/services/generated";
import { inr } from "../format";
import { Sheet } from "../wants/Sheet";
import { savingsText } from "./words";

type Which = "goals" | "savings" | "office_travel" | "donation" | "travel";

/** One small box: a name, one figure, one line under it. Tap for the working. */
function Box({ name, figure, line, onOpen }: { name: string; figure: string; line: string; onOpen: () => void }) {
  return (
    <button
      type="button"
      aria-label={`${name}: ${figure}, ${line}`}
      onClick={onOpen}
      className="flex min-h-11 min-w-0 cursor-pointer flex-col gap-1 rounded-card border border-separator p-3 text-left transition-colors duration-180 ease-state hover:border-foreground"
    >
      <span className="text-label-md text-muted-foreground">{name}</span>
      <span className="whitespace-nowrap font-metric text-metric-lg max-sm:text-[clamp(16px,4.8vw,22px)] font-bold tabular-nums text-foreground">{figure}</span>
      <span className="text-body-sm text-muted-foreground">{line}</span>
    </button>
  );
}

const fixedLine = (b: FixedBox) => `${inr(b.paid_paise)} of ${inr(b.amount_paise)} paid`;

/** The boxes under Myself and Dates on Today: goals, savings, office travel, donation, travel. The
 *  engine sends every figure; a box with nothing behind it is not drawn. Display only. */
export function Segments({ plan }: { plan: Plan }) {
  const [open, setOpen] = useState<Which | null>(null);
  const s = plan.pots.segments;
  // A plan saved before the boxes existed has none: draw nothing rather than fail.
  if (!s) return null;
  const close = () => setOpen(null);
  const fixed = (which: "office_travel" | "donation", name: string, b: FixedBox | null) =>
    b && <Box key={which} name={name} figure={inr(b.left_paise)} line={`to pay · ${fixedLine(b)}`} onOpen={() => setOpen(which)} />;
  return (
    <>
      <div className="grid grid-cols-2 gap-3">
        {s.goals && <Box name="Goals" figure={inr(s.goals.this_month_paise)} line={`this month · ${s.goals.count} ${s.goals.count === 1 ? "goal" : "goals"}`} onOpen={() => setOpen("goals")} />}
        {s.reserve_balance_paise !== null && (
          <Box name="Savings" figure={inr(s.reserve_balance_paise)} line={plan.pots.savings.short_paise > 0 ? `${inr(plan.pots.savings.short_paise)} short` : "in the reserve"} onOpen={() => setOpen("savings")} />
        )}
        {fixed("office_travel", "Office travel", s.office_travel)}
        {fixed("donation", "Donation", s.donation)}
        {s.travel_paise > 0 && <Box name="Travel" figure={inr(s.travel_paise)} line="spent this pay period" onOpen={() => setOpen("travel")} />}
      </div>
      {open === "goals" && s.goals && (
        <Sheet title="Goals" onClose={close}>
          <p className="m-0 text-body-md text-foreground">
            {inr(s.goals.this_month_paise)} goes towards your goals this month.
            {s.goals.needs_monthly_paise > 0 && ` To make their dates they need ${inr(s.goals.needs_monthly_paise)} a month.`}
          </p>
          <div>
            <PillLink to="/money" className="min-h-11">
              Open Money
            </PillLink>
          </div>
        </Sheet>
      )}
      {open === "savings" && s.reserve_balance_paise !== null && (
        <Sheet title="Savings" onClose={close}>
          <p className="m-0 text-body-md text-foreground">{inr(s.reserve_balance_paise)} in the reserve.</p>
          <p className="m-0 text-body-md text-foreground">{savingsText(plan.pots.savings)}</p>
        </Sheet>
      )}
      {(open === "office_travel" || open === "donation") && (
        <Sheet title={open === "office_travel" ? "Office travel" : "Donation"} onClose={close}>
          {(() => {
            const b = open === "office_travel" ? s.office_travel : s.donation;
            return b ? (
              <p className="m-0 text-body-md text-foreground">
                {fixedLine(b)}. {inr(b.left_paise)} is still held for it until payday.
              </p>
            ) : null;
          })()}
        </Sheet>
      )}
      {open === "travel" && (
        <Sheet title="Travel" onClose={close}>
          <p className="m-0 text-body-md text-foreground">
            {inr(s.travel_paise)} spent on travel this pay period. Office travel and date travel are counted in their own boxes.
          </p>
        </Sheet>
      )}
    </>
  );
}
