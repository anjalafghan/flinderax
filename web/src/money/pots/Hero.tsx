import { personalOver } from "./usage";
import type { ReactNode } from "react";
import { useState } from "react";

import { PillLink, Panel, SectionHead } from "@/components/ui/panel";
import type { FixedBox, Plan } from "@/services/generated";
import { cn } from "@/utils/cn";
import { HowLine } from "../HowLine";
import { inr } from "../format";
import { Sheet } from "../wants/Sheet";
import { DateCheck } from "./DateCheck";
import { Link } from "react-router-dom";
import "./overview.css";
import { FillBar } from "./PotBars";
import { PotRing } from "./PotRing";

type Which = "office_travel" | "donation";

/** One pot: a dot and a name, the figure left, a line under it, and a bar that fills as it is used. Tap for the working. */
function Tile({
  name,
  dot,
  figure,
  line,
  onOpen,
  children,
  detail,
}: {
  name: string;
  dot: string;
  figure: string;
  line: string;
  onOpen: () => void;
  children?: ReactNode;
  detail?: string;
}) {
  return (
    <button
      type="button"
      aria-label={`${name}: ${figure}, ${line}${detail ? " · " + detail : ""}`}
      onClick={onOpen}
      className="flex min-h-11 min-w-0 cursor-pointer flex-col gap-1.5 rounded-input border border-separator bg-raised p-3 text-left transition-colors duration-180 ease-state hover:border-foreground"
    >
      <span className="inline-flex items-center gap-1.5 text-label-sm uppercase tracking-wider text-muted-foreground">
        <span aria-hidden className={cn("h-1.5 w-1.5 shrink-0 rounded-pill", dot)} />
        {name}
      </span>
      <span className="whitespace-nowrap font-metric text-[clamp(18px,5.6vw,24px)] font-bold leading-7 tabular-nums text-foreground">{figure}</span>
      <span className="text-body-sm text-muted-foreground">{line}</span>
      {children}
    </button>
  );
}

const fixedLine = (b: FixedBox) => `${inr(b.paid_paise)} of ${inr(b.amount_paise)} paid`;

/**
 * Today's spending pots. Myself and Dates are rings (the money you have left, one figure, tap for
 * Money); Office travel and Donation are bars that fill as they are paid. Then how much is mine, the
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
          <PotRing name="Myself" dot="bg-accent-blue" stroke="stroke-accent-blue" left={myself.left_paise} of={myself.of_paise} over={over > 0} />
          {dates && <PotRing name="Dates" dot="bg-blush" stroke="stroke-blush" left={datesLeft} of={dates.of_paise} over={datesLeft < 0} />}
          {s?.office_travel && (
            <Tile name="Office travel" dot="bg-foreground" figure={inr(s.office_travel.left_paise)} line="to pay" detail={fixedLine(s.office_travel)} onOpen={() => setOpen("office_travel")}>
              <FillBar name="Office travel" amount={s.office_travel.paid_paise} total={s.office_travel.amount_paise} verb="paid" />
            </Tile>
          )}
          {s?.donation && (
            <Tile name="Donation" dot="bg-foreground" figure={inr(s.donation.left_paise)} line="to pay" detail={fixedLine(s.donation)} onOpen={() => setOpen("donation")}>
              <FillBar name="Donation" amount={s.donation.paid_paise} total={s.donation.amount_paise} verb="paid" />
            </Tile>
          )}
        </div>
        {s && s.travel_paise > 0 && (
          <p className="m-0 text-body-sm text-muted-foreground">
            Travel {inr(s.travel_paise)} spent this period. Office and Dates keep their own.
          </p>
        )}
        {over > 0 && (
          <Link className="flex min-h-11 items-center text-body-md font-semibold text-accent-red no-underline hover:underline" to="/me#cover">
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
