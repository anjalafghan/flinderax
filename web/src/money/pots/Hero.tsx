import { personalOver } from "./usage";
import { useState } from "react";

import { PillLink, Panel, SectionHead } from "@/components/ui/panel";
import type { FixedBox, Plan } from "@/services/generated";
import { HowLine } from "../HowLine";
import { inr } from "../format";
import { Sheet } from "@/components/ui/sheet";
import { DateCheck } from "./DateCheck";
import { Link } from "react-router-dom";
import "./overview.css";
import { PotRing } from "./PotRing";

type Which = "office_travel" | "donation";

const fixedLine = (b: FixedBox) => `${inr(b.paid_paise)} of ${inr(b.amount_paise)} paid`;

/**
 * Today's spending pots. All four pots are rings: the arc is the money still left, one figure in the middle. Myself and
 * Dates open Money; Office travel and Donation open their working. Then how much is mine, the
 * date check and the sheets for the fixed payments.
 */
export function Hero({ plan }: { plan: Plan }) {
  const [open, setOpen] = useState<Which | null>(null);
  const { myself, dates } = plan.pots;
  const s = plan.pots.segments;
  const close = () => setOpen(null);
  const over = personalOver(plan);
  const datesLeft = plan.spending.dates?.left_paise ?? dates?.left_paise ?? 0;
  return (
    <>
      <Panel aria-labelledby="pots-h" className="surface-enter flex flex-col gap-3">
        <SectionHead id="pots-h" title="Spending pots" />
        <div className="grid grid-cols-2 gap-2">
          <PotRing name="Myself" dot="bg-accent-blue" stroke="stroke-accent-blue" left={plan.daily && over ? -over : myself.left_paise} of={myself.of_paise} over={over > 0} />
          {dates && <PotRing name="Dates" dot="bg-blush" stroke="stroke-blush" left={datesLeft < 0 ? datesLeft : dates.left_paise} of={dates.of_paise} over={datesLeft < 0} />}
          {s?.office_travel && (
            <PotRing name="Office travel" dot="bg-foreground" stroke="stroke-foreground" verb="to pay" left={s.office_travel.left_paise} of={s.office_travel.amount_paise} onOpen={() => setOpen("office_travel")} />
          )}
          {s?.donation && (
            <PotRing name="Donation" dot="bg-foreground" stroke="stroke-foreground" verb="to pay" left={s.donation.left_paise} of={s.donation.amount_paise} onOpen={() => setOpen("donation")} />
          )}
        </div>
        {s && s.travel_paise > 0 && (
          <p className="m-0 text-body-sm text-muted-foreground">
            Travel {inr(s.travel_paise)} spent this period. Office and Dates keep their own.
          </p>
        )}
        {over > 0 && !plan.daily && (
          <Link className="flex min-h-11 items-center text-body-md font-semibold text-accent-red no-underline hover:underline" to="/money/budget">
            Myself is {inr(over)} over · Review coverage ↗
          </Link>
        )}
      </Panel>
      <div className="joy-overview flex flex-col gap-6">
        {plan.budget?.personal && (
          <details className="joy-block maths">
            <summary>How much is mine? · {inr(myself.of_paise)} allowance</summary>
            <HowLine how={plan.budget.personal.how} />
            {plan.budget.goals
              .filter((g) => g.bucket === "wants" && g.this_month_paise > 0)
              .map((g) => (
                <div key={g.id} className="joy-line">
                  <span>{g.name} · included in wants goals</span>
                  <b>{inr(g.this_month_paise)}</b>
                </div>
              ))}
            <p>Card purchases count on their transaction date. Cards without purchase or refund records use a snapshot estimate when available.</p>
            <Link to="/money#payment-check">Compare card charges ↗</Link>
          </details>
        )}
        <DateCheck plan={plan} />
      </div>
      {(open === "office_travel" || open === "donation") && (
        <Sheet title={open === "office_travel" ? "Office travel" : "Donation"} onClose={close}>
          <PillLink to="/money/fixed">See fixed payments</PillLink>
          {(() => {
            const b = open === "office_travel" ? s?.office_travel : s?.donation;
            return b ? (
              <p className="m-0 text-body-md text-foreground">
                {fixedLine(b)}. {inr(b.left_paise)} is still held for it until payday.
              </p>
            ) : null;
          })()}
        </Sheet>
      )}
    </>
  );
}
