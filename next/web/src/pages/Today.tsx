import { ChevronRight } from "lucide-react";
import { inr, shortDate } from "@/money/format";
import { Link } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { usePlan } from "@/money/api";
import { Hero } from "@/money/pots/Hero";
import { KeptMoney } from "@/money/pots/KeptMoney";
import { SafeHero } from "@/money/pots/SafeHero";
import { StatusCard } from "@/money/pots/StatusCard";
import { SavingsDip } from "@/money/pots/SavingsDip";
import { Alerts } from "@/today/Alerts";
import { useToday } from "@/today/api";
import { LifeLine } from "@/today/LifeLine";
import { Spent } from "@/today/Spent";
import { WeekTicks } from "@/today/WeekTicks";

/** Today: the status, safe to spend, the spending pots, the kept money, the savings dip, what needs you, the week, the People nudge and the life line. */
export default function TodayPage() {
  const query = usePlan();
  const today = useToday();
  const plan = query.data;
  const topUp = plan?.actions?.find((a) => a.fixed_top_up)?.fixed_top_up;
  const cards = plan?.actions?.filter((a) => a.ledger?.kind === "card_bill") ?? [];
  const bank = plan?.accounts.find((a) => a.role === "spending");
  const reserve = plan?.accounts.find((a) => a.account_id === plan.pots.savings.account_id);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-4 px-4 py-4 md:gap-6 md:px-8 md:py-8">
      {query.error && (
        <Panel role="alert" className="text-body-md text-accent-red">
          Money didn't load: {query.error.message}
        </Panel>
      )}
      {plan && (
        <>
          <StatusCard plan={plan} bank={bank} updatedAt={query.dataUpdatedAt} />
          <SafeHero plan={plan} />
          {(topUp || cards.length > 0) && (
            <Link to="/money#transfers" className="flex items-center justify-between gap-3 rounded-card border border-separator bg-card p-4">
              <span className="flex flex-col gap-1 text-body-md">
                <strong>{topUp ? `Fixed payments · ${inr(topUp.amount_paise)} short` : "Review card bills"}</strong>
                {topUp && <span>Before {shortDate(topUp.before)} · {topUp.to}</span>}
                {cards.map(({ ledger }) => {
                  const card = plan.cards.find((c) => c.card_id === ledger?.key.split(":")[0]);
                  return ledger && <span key={ledger.key}>{card?.name ?? "Card"} · {inr(ledger.amount_paise)} to set aside</span>;
                })}
                <span className="font-semibold text-body-sm">Review in Money</span>
              </span>
              <ChevronRight aria-hidden className="shrink-0" size={18} />
            </Link>
          )}
          <Hero plan={plan} />
          <KeptMoney plan={plan} />
          <Spent plan={plan} />
          <SavingsDip savings={plan.pots.savings} accountName={reserve?.name ?? "Savings"} />
          <Alerts alerts={today.data?.alerts ?? []} />
          {today.data && (
            <>
              <WeekTicks week={today.data.week} treatJarPaise={today.data.treat_jar_paise} />
              {today.data.people_nudge && (
                <Link to="/people" viewTransition className="inline-flex min-h-11 items-center text-body-md font-semibold text-foreground underline-offset-2 hover:underline">
                  {today.data.people_nudge}
                </Link>
              )}
              <LifeLine text={today.data.life_line} />
            </>
          )}
        </>
      )}
    </main>
  );
}
