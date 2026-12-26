import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState } from "react";
import type { Plan } from "@/services/generated";
import { ChevronDown, ChevronRight } from "lucide-react";
import { inr, shortDate } from "@/money/format";
import { Link } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { usePlan } from "@/money/api";
import { Hero } from "@/money/pots/Hero";
import { ReviewLink } from "@/money/planning/ReviewLink";
import { KeptMoney } from "@/money/pots/KeptMoney";
import { SafeHero } from "@/money/pots/SafeHero";
import { Standing } from "@/money/pots/Standing";
import { Freshness } from "@/money/pots/Freshness";
import { DailyFocus } from "@/money/daily/DailyFocus";
import { SavingsDip } from "@/money/pots/SavingsDip";
import { ToReview } from "@/money/ToReview";
import { Alerts } from "@/today/Alerts";
import { useToday } from "@/today/api";
import { LifeLine } from "@/today/LifeLine";
import { Spent } from "@/today/Spent";
import { Habits } from "@/me/Habits";
import { MonthlyPractice } from "@/me/Practice";
import { WeekTicks } from "@/today/WeekTicks";

/** Point to the next real task. What waits for an answer is asked by `ToReview`. */
function NextStep({ plan }: { plan: Plan }) {
  if (plan.pay_waiting_text)
    return (
      <Link to="/money" className="flex min-h-11 items-center justify-between gap-2 rounded-input bg-raised p-3 text-body-md font-semibold">
        {plan.pay_waiting_text}
        <ChevronRight size={16} aria-hidden className="shrink-0" />
      </Link>
    );
  if (plan.daily) return <DailyFocus plan={plan} />;
  const actions = plan.actions ?? [];
  const fixed = actions.find((a) => a.fixed_top_up)?.fixed_top_up;
  const bills = actions.filter((a) => a.ledger?.kind === "card_bill");
  const card = (bills.find((a) => a.severity === "urgent") ?? bills[0])?.ledger;
  const bill = plan.cards?.find((c) => c.card_id === card?.key.split(":")[0]);
  const pending = actions.find((a) => a.ledger?.kind === "take_back")?.ledger;
  const savings = actions.find((a) => a.ledger?.kind === "allocation")?.ledger;
  let to = "/money#transfers";
  let text;
  if (fixed) text = `Fixed payments · ${inr(fixed.amount_paise)} short before ${shortDate(fixed.before)}`;
  else if (card) text = `Set aside ${inr(card.amount_paise)} for ${bill?.name ?? "your card"}`;
  else if (pending) text = `Finish moving ${inr(pending.amount_paise)} back`;
  else if (savings)
    text = savings.amount_paise > 0 ? `Review the ${inr(savings.amount_paise)} savings transfer` : "Review this month’s savings shortfall";
  else if (plan.pots.savings.short_paise && !plan.pots.savings.gap_paise) {
    text = `Check how ${inr(plan.pots.savings.short_paise)} will be restored to savings`;
    to = "/money/goals";
  } else if (actions.length && !plan.pots.savings.gap_paise) text = actions[0]?.text;
  if (!text) return null;
  return (
    <Link to={to} className="flex min-h-11 items-center justify-between gap-2 rounded-input bg-raised p-3 text-body-md font-semibold">
      {text}
      <ChevronRight size={16} aria-hidden className="shrink-0" />
    </Link>
  );
}

export default function TodayPage() {
  const query = usePlan();
  const today = useToday();
  const plan = query.data;
  const [expanded, setExpanded] = useState(false);
  const bank = plan?.accounts.find((a) => a.role === "spending");
  const reserve = plan?.accounts.find((a) => a.account_id === plan.pots.savings.account_id);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-4 px-4 py-4 md:gap-6 md:px-8 md:py-8">
      {query.error && (
        <Panel role="alert" className="text-body-md text-accent-red">
          Money didn't load: {query.error.message}
        </Panel>
      )}
      {query.isPending && <CardsSkeleton label="Loading today" />}
      {((query.error && !plan) || (today.error && !today.data)) && <Habits brief />}
      {plan && (
        <>
          <h1 className="sr-only">Today</h1>
          <div className="grid items-start gap-4 lg:grid-cols-12 lg:gap-6">
            <div className="flex min-w-0 flex-col gap-4 lg:col-span-8">
              <SafeHero plan={plan}>
                <NextStep plan={plan} />
                <Freshness account={bank} updatedAt={query.dataUpdatedAt} />
              </SafeHero>
              <ToReview plan={plan} />
              <Standing plan={plan} />
              {/* The rest is asked by "To review"; a gap the card above already says is not said twice. */}
              <Alerts alerts={(today.data?.alerts ?? []).filter((a) => a.kind === "gap" && !plan.standing?.short_text)} />
              <div className="flex flex-col gap-3">
                <button
                  type="button"
                  aria-expanded={expanded}
                  aria-controls="pot-details"
                  onClick={() => setExpanded(!expanded)}
                  className="flex min-h-11 items-center justify-between gap-2 rounded-card border border-separator bg-card px-4 py-3 text-left md:px-6"
                >
                  <span className="flex flex-wrap items-baseline gap-x-4 gap-y-1">
                    <strong className="text-body-md">Pots and payments</strong>
                    {plan.pots.dates && <span className="text-body-sm tabular-nums">Dates · {inr(plan.pots.dates.left_paise)} ready</span>}
                    {plan.pots.needs?.of_paise > 0 && (
                      <span className="text-body-sm tabular-nums">Needs · {inr(plan.pots.needs.left_paise)} left to pay</span>
                    )}
                  </span>
                  <ChevronDown size={18} aria-hidden className={expanded ? "rotate-180 shrink-0" : "shrink-0"} />
                </button>
                <div id="pot-details" hidden={!expanded}>
                  {expanded && (
                    <div className="flex flex-col gap-4">
                      <Spent plan={plan} />
                      <Hero plan={plan} />
                      <KeptMoney plan={plan} />
                      <SavingsDip savings={plan.pots.savings} accountName={reserve?.name ?? "Savings"} />
                      <ReviewLink />
                    </div>
                  )}
                </div>
              </div>
            </div>
            {today.data && (
              <div className="flex min-w-0 flex-col gap-4 lg:col-span-4">
                <Habits brief />
                <MonthlyPractice brief />
                <WeekTicks week={today.data.week} treatJarPaise={today.data.treat_jar_paise} />
                {today.data.people_nudge && (
                  <Link
                    to="/people"
                    viewTransition
                    className="inline-flex min-h-11 items-center text-body-md font-semibold text-foreground underline-offset-2 hover:underline"
                  >
                    {today.data.people_nudge}
                  </Link>
                )}
                <LifeLine text={today.data.life_line} />
              </div>
            )}
          </div>
        </>
      )}
    </main>
  );
}
