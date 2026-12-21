import { Link } from "react-router-dom";
import { useState } from "react";

import { PillLink, Panel, SectionHead } from "@/components/ui/panel";
import type { Plan } from "@/services/generated";
import { inr } from "../format";
import { Sheet } from "../wants/Sheet";
import { DrainBar } from "./PotBars";
import { backText, needsText, savingsText } from "./words";

type Which = "goals" | "savings";

function Row({ name, of, total, children }: { name: string; of: string; total: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <span className="inline-flex items-center gap-1.5 text-label-sm uppercase tracking-wider text-muted-foreground">
          <span aria-hidden className="h-1.5 w-1.5 shrink-0 rounded-pill bg-accent-emerald" />
          {name}
        </span>
        <span className="font-mono text-mono-md tabular-nums text-foreground">
          {of} <span className="font-sans text-body-sm font-normal text-muted-foreground">of {total}</span>
        </span>
      </div>
      {children}
    </div>
  );
}

const caption = "flex items-center justify-between gap-3 text-body-sm";

/**
 * Money that is kept, not spent: Needs, Savings and Goals. Each bar starts full and green and drains
 * as money goes out, with what was taken out in red. Display only: every figure comes from the plan.
 */
export function KeptMoney({ plan }: { plan: Plan }) {
  const [open, setOpen] = useState<Which | null>(null);
  const { needs, savings, segments: s } = plan.pots;
  const reserve = plan.accounts.find((a) => a.account_id === savings.account_id);
  const goals = plan.budget?.goals?.filter((g) => g.target_paise > 0) ?? [];
  const goalTotal = goals.reduce((n, g) => n + g.target_paise, 0);
  const goalSaved = goals.reduce((n, g) => n + Math.min(g.saved_paise, g.target_paise), 0);
  const balance = s?.reserve_balance_paise ?? null;
  const back = backText(savings);
  const showNeeds = needs && needs.of_paise > 0;
  const showGoals = s?.goals && goalTotal > 0;
  if (!showNeeds && balance === null && !showGoals) return null;
  const close = () => setOpen(null);
  return (
    <>
      <Panel aria-labelledby="kept-h" className="flex flex-col gap-4">
        <SectionHead id="kept-h" title="Kept money" note="drains as money goes out" />
        {showNeeds && (
          <Row name="Needs" of={inr(needs.left_paise)} total={inr(needs.of_paise)}>
            <DrainBar name="Needs" held={needs.left_paise} total={needs.of_paise} />
            <span className={caption}>
              <Link to="/money/fixed" viewTransition className="inline-flex min-h-11 items-center text-accent-emerald underline decoration-separator underline-offset-4">
                {needsText(needs.left_paise)}
              </Link>
              <span className="text-accent-red">{inr(needs.of_paise - needs.left_paise)} paid out</span>
            </span>
          </Row>
        )}
        {balance !== null && (
          <Row name="Savings" of={inr(balance)} total={inr(balance + savings.short_paise)}>
            <DrainBar name="Savings" held={balance} total={balance + savings.short_paise} />
            <span className={caption}>
              <button
                type="button"
                aria-label={`Savings: ${inr(balance)}, ${reserve?.name ?? "Reserve"}`}
                onClick={() => setOpen("savings")}
                className="min-h-11 min-w-11 text-left text-accent-emerald underline decoration-separator underline-offset-4">
                {reserve?.name ?? "Reserve"}
              </button>
              {savings.short_paise > 0 && <span className="text-accent-red">{inr(savings.short_paise)} taken out</span>}
            </span>
            {back && <span className="text-body-sm text-muted-foreground">{back}</span>}
          </Row>
        )}
        {showGoals && s?.goals && (
          <Row name="Goals" of={inr(goalSaved)} total={inr(goalTotal)}>
            <DrainBar name="Goals" held={goalSaved} total={goalTotal} taken={0} verb="funded" />
            <span className={caption}>
              <button
                type="button"
                aria-label={`Goals: ${inr(s.goals.this_month_paise)}, this month · ${s.goals.count} ${s.goals.count === 1 ? "goal" : "goals"}`}
                onClick={() => setOpen("goals")}
                className="min-h-11 min-w-11 text-left text-accent-emerald underline decoration-separator underline-offset-4">
                {inr(s.goals.this_month_paise)} this month · {s.goals.count} {s.goals.count === 1 ? "goal" : "goals"}
              </button>
              <span className="text-muted-foreground">{inr(goalTotal - goalSaved)} to go</span>
            </span>
          </Row>
        )}
        <p className="m-0 text-body-sm text-muted-foreground">Full green is untouched. Red is money already taken out.</p>
      </Panel>
      {open === "goals" && s?.goals && (
        <Sheet title="Goals" onClose={close}>
          <p className="m-0 text-body-md text-foreground">
            {inr(s.goals.this_month_paise)} goes towards your goals this month.
            {s.goals.needs_monthly_paise > 0 && ` To make their dates they need ${inr(s.goals.needs_monthly_paise)} a month.`}
          </p>
          <div>
            <PillLink to="/money/goals" className="min-h-11">
              Open goals
            </PillLink>
          </div>
        </Sheet>
      )}
      {open === "savings" && balance !== null && (
        <Sheet title="Savings" onClose={close}>
          <p className="m-0 text-body-md text-foreground">{inr(balance)} in the reserve.</p>
          <p className="m-0 text-body-md text-foreground">{savingsText(savings)}</p>
          {reserve?.earmarks.map((e, i) => (
            <p key={i}>
              {e.label} · {inr(e.paise)}
            </p>
          ))}
          <PillLink to="/money/accounts">Review accounts</PillLink>
        </Sheet>
      )}
    </>
  );
}
