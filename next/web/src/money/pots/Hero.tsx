import { personalOver } from "./usage";
import type { ReactNode } from "react";
import { useState } from "react";

import { PillLink, Panel } from "@/components/ui/panel";
import type { PotOut, Plan } from "@/services/generated";
import { cn } from "@/utils/cn";
import { DatesPart } from "../HeldSheet";
import { HowLine } from "../HowLine";
import { inr, shortDate } from "../format";
import { Sheet } from "../wants/Sheet";
import { Progress } from "./Progress";
import { DateCheck } from "./DateCheck";
import { Link } from "react-router-dom";
import "./overview.css";
import { Segments } from "./Segments";
import { heldWords } from "../words";
import { perDay } from "./words";

type Which = "myself" | "dates";

function Pot({ name, pot, onOpen, note, plan }: { name: Which; pot: PotOut; onOpen: () => void; note?: string; plan: Plan }) {
  const shared = name === "dates";
  const title = shared ? "Dates" : "Myself";
  const remaining = (shared ? plan.spending.dates?.left_paise : plan.spending.personal_left_paise) ?? pot.left_paise;
  const over = shared ? Math.max(0, -remaining) : personalOver(plan);
  const used = shared ? plan.spending.dates?.spent_paise ?? pot.of_paise - remaining : pot.of_paise - remaining + over;
  const display = shared ? Math.max(0, remaining) : pot.left_paise;
  return (
    <div className={cn("pot-tile", name, over > 0 && "has-over")}>
      <h2>
        {title}
        <span aria-hidden className="stack-mark">
          <i />
          <i />
          <i />
        </span>
      </h2>
      <button type="button" aria-label={title + ": how " + inr(display) + " is worked out"} onClick={onOpen}>
        <strong>{inr(display)}</strong>
        <span>{shared ? inr(pot.left_paise) + " ready now" : perDay(pot)}</span>
        {shared || plan.spending.tracked ? (
          <Progress name={title} amount={used} total={pot.of_paise} />
        ) : (
          <span>Estimated · tracking incomplete</span>
        )}
        {over > 0 && <b className="concern">{inr(over)} over budget</b>}
        {pot.held_back_paise > 0 && <span className="concern">{inr(pot.held_back_paise)} funding gap</span>}
        {note && <span>{note}</span>}
        <span className="trace">See calculation ↗</span>
      </button>
    </div>
  );
}

/** Today's card: what is left to spend until payday, split into Myself and Dates (S5-R3). */
export function Hero({ plan, rollover }: { plan: Plan; rollover?: ReactNode }) {
  const [open, setOpen] = useState<Which | null>(null);
  const { myself, dates } = plan.pots;
  // Older saved plans have no segments.
  const calendar = plan.period.next_income && plan.period.next_income.arrives !== plan.period.until;
  const dateTravel = plan.pots.segments?.date_travel_paise ?? 0;
  const onTrack =
    plan.status === "green" && !plan.spending.overspend_paise && !dates?.held_back_paise && !myself.held_back_paise && !plan.pots.savings.short_paise;
  const bank = plan.accounts.find((a) => a.role === "spending")?.name ?? "Your account";
  return (
    <Panel aria-labelledby="left-h" className="surface-enter flex flex-col gap-3 joy-overview">
      <div className="pot-heading">
        <h1 id="left-h" className="m-0 text-section-title text-foreground">
          {calendar ? "Left to spend this month" : "Left to spend until payday"}
        </h1>
        <span className={onTrack ? "positive" : "concern"}>{onTrack ? "On track" : "Review plan"}</span>
      </div>
      <p className="m-0 text-body-sm text-muted-foreground">
        {calendar ? `New budget on ${shortDate(plan.period.until)}` : `until ${shortDate(plan.period.until)}, payday`}
      </p>
      <div className={cn("pair grid gap-3", dates ? "grid-cols-2" : "grid-cols-1")}>
        <Pot plan={plan} name="myself" pot={myself} onOpen={() => setOpen("myself")} />
        {dates && (
          <Pot
            plan={plan}
            name="dates"
            pot={dates}
            onOpen={() => setOpen("dates")}
            note={dateTravel > 0 ? `${inr(dateTravel)} on date travel` : undefined}
          />
        )}
      </div>
      {personalOver(plan) > 0 && (
        <Link className="over-action" to="/me#cover">
          Myself is {inr(personalOver(plan))} over · Review coverage ↗
        </Link>
      )}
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
          <p>Usage includes estimates from card snapshots. If a statement is missing, your balance may change.</p>
          <Link to="/money#payment-check">Compare card charges ↗</Link>
        </details>
      )}
      <DateCheck plan={plan} />
      <Segments plan={plan} />
      {open === "dates" && dates && (
        <Sheet title="Dates" onClose={() => setOpen(null)}>
          <p className="m-0 font-mono text-body-md tabular-nums text-foreground">{inr(dates.left_paise)} ready now</p>
          {dates.held_back_paise > 0 && (
            <p className="m-0 text-body-md text-foreground">
              {inr(dates.held_back_paise)} is unavailable in {bank} after other commitments.
            </p>
          )}
          {plan.spending.dates && (
            <p>
              {inr(plan.spending.dates.allowance_paise)} budget − {inr(plan.spending.dates.spent_paise)} spent = {inr(plan.spending.dates.left_paise)}{" "}
              remaining. Date travel is included.
            </p>
          )}
          {plan.in_hand && (
            <div>
              <strong>{inr(plan.in_hand.in_hand_paise)} in hand</strong>
              {plan.in_hand.held
                .filter((h) => h.kind !== "dates" && h.paise > 0)
                .map((h, i) => (
                  <p key={i}>
                    {inr(h.paise)} {heldWords(h)}
                  </p>
                ))}
              <Link to="/money">Review holds and accounts ↗</Link>
            </div>
          )}
          <DatesPart plan={plan} />
          <Link to="/money/transactions">Trace payments ↗</Link>
        </Sheet>
      )}
      {open === "myself" && (
        <Sheet title="Myself" onClose={() => setOpen(null)}>
          {rollover}
          {plan.budget?.personal && <HowLine how={plan.budget.personal.how} />}
          {plan.spending.tracked && (
            <div>
              <p>
                {inr(plan.spending.spent_paise)} tracked spending − {inr(plan.spending.dates?.spent_paise ?? 0)} in Dates ={" "}
                {inr(Math.max(0, plan.spending.spent_paise - (plan.spending.dates?.spent_paise ?? 0)))} personal spending after excluding Dates.
              </p>
              {plan.budget?.wants_listed_paise > 0 && <p>+ {inr(plan.budget.wants_listed_paise)} reserved for planned wants</p>}
              {plan.spending.before_tracking_paise > 0 && <p>+ {inr(plan.spending.before_tracking_paise)} assumed used before tracking</p>}
              <p>
                {inr(myself.of_paise)} allowance − {inr(myself.of_paise - plan.spending.personal_left_paise + personalOver(plan))} used ={" "}
                {inr(plan.spending.personal_left_paise - personalOver(plan))} remaining
              </p>
            </div>
          )}
          <Link to="/money/transactions">Review transactions ↗</Link>
          <p className="m-0 font-mono text-body-md tabular-nums text-foreground">{inr(myself.left_paise)} ready now</p>
          {myself.held_back_paise > 0 && (
            <p className="m-0 text-body-md text-foreground">
              {inr(myself.held_back_paise)} is unavailable in {bank} after other commitments.
            </p>
          )}
          <div className="flex flex-col gap-1 border-t border-separator pt-3">
            <span className="text-label-sm text-muted-foreground">How it adds up</span>
            <HowLine how={plan.safe_to_spend.how} />
          </div>
          <div>
            <PillLink to="/money" className="min-h-11">
              Open Money
            </PillLink>
          </div>
        </Sheet>
      )}
    </Panel>
  );
}
