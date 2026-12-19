import type { ReactNode } from "react";
import { useState } from "react";

import { Eyebrow, PillLink, Panel } from "@/components/ui/panel";
import type { PotOut, Plan } from "@/services/generated";
import { cn } from "@/utils/cn";
import { DatesPart } from "../HeldSheet";
import { HowLine } from "../HowLine";
import { inr, shortDate } from "../format";
import { Sheet } from "../wants/Sheet";
import { Segments } from "./Segments";
import { perDay, potLine } from "./words";

type Which = "myself" | "dates";

/** A display ratio of two engine figures for the bar's width; it is never shown as a number. */
const fill = (p: PotOut) => (p.of_paise > 0 ? Math.max(0, Math.min(100, (p.left_paise / p.of_paise) * 100)) : 0);

/** One pot: its name, what is left (tap for the working), a bar, per day, and what is held back. */
function Pot({ name, pot, bank, onOpen, note }: { name: string; pot: PotOut; bank: string; onOpen: () => void; note?: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-2 rounded-card border border-separator p-3">
      <h2 className="m-0 text-label-md text-muted-foreground">{name}</h2>
      <button
        type="button"
        aria-label={`${name}: how ${inr(pot.left_paise)} is worked out`}
        onClick={onOpen}
        className={cn(
          "min-h-11 cursor-pointer whitespace-nowrap text-left font-metric text-metric-xl max-sm:text-[clamp(18px,5.6vw,26px)] font-bold tabular-nums transition-colors duration-180 ease-state hover:underline",
          pot.left_paise < 0 ? "text-accent-red" : "text-foreground",
        )}
      >
        {inr(pot.left_paise)}
      </button>
      <span
        role="progressbar"
        aria-label={`${name} left`}
        aria-valuemin={0}
        aria-valuenow={Math.max(0, Math.min(pot.left_paise, pot.of_paise))}
        aria-valuemax={pot.of_paise}
        aria-valuetext={potLine(pot)}
        className="block h-2 overflow-hidden rounded-pill border border-separator bg-card"
      >
        <span className="block h-full bg-foreground transition-[width] duration-180 ease-state" style={{ width: `${fill(pot)}%` }} />
      </span>
      <p className="m-0 font-mono text-body-sm tabular-nums text-foreground">{potLine(pot)}</p>
      <p className="m-0 text-body-sm text-muted-foreground">{perDay(pot)}</p>
      {note && <p className="m-0 text-body-sm text-muted-foreground">{note}</p>}
      {pot.held_back_paise > 0 && (
        <button
          type="button"
          onClick={onOpen}
          className="min-h-11 cursor-pointer text-left text-body-sm text-foreground underline decoration-separator underline-offset-4 hover:decoration-foreground"
        >
          {inr(pot.held_back_paise)} held back: {bank} holds less than your allowance
        </button>
      )}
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
  const bank = plan.accounts.find((a) => a.role === "spending")?.name ?? "Your account";
  return (
    <Panel aria-labelledby="left-h" className="surface-enter flex flex-col gap-3">
      <Eyebrow dot="emerald">Money</Eyebrow>
      <h1 id="left-h" className="m-0 text-section-title text-foreground">
        {calendar ? "Left to spend this month" : "Left to spend until payday"}
      </h1>
      <p className="m-0 text-body-sm text-muted-foreground">{calendar ? `New budget on ${shortDate(plan.period.until)}` : `until ${shortDate(plan.period.until)}, payday`}</p>
      <div className={cn("grid gap-3", dates ? "grid-cols-2" : "grid-cols-1")}>
        <Pot name="Myself" pot={myself} bank={bank} onOpen={() => setOpen("myself")} />
        {dates && <Pot name="Dates" pot={dates} bank={bank} onOpen={() => setOpen("dates")} note={dateTravel > 0 ? `${inr(dateTravel)} on date travel this pay period` : undefined} />}
      </div>
      <Segments plan={plan} />
      {open === "dates" && dates && (
        <Sheet title="Dates" onClose={() => setOpen(null)}>
          <p className="m-0 font-mono text-body-md tabular-nums text-foreground">{potLine(dates)}</p>
          {dates.held_back_paise > 0 && (
            <p className="m-0 text-body-md text-foreground">
              {inr(dates.held_back_paise)} is held back: {bank} holds less than the Dates money left.
            </p>
          )}
          <DatesPart plan={plan} />
        </Sheet>
      )}
      {open === "myself" && (
        <Sheet title="Myself" onClose={() => setOpen(null)}>
          {rollover}
          <p className="m-0 font-mono text-body-md tabular-nums text-foreground">{potLine(myself)}</p>
          {myself.held_back_paise > 0 && (
            <p className="m-0 text-body-md text-foreground">
              {inr(myself.held_back_paise)} is held back: {bank} holds less than your allowance left, so the rest waits for it.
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
