import { PersonalRollover } from "@/money/PersonalRollover";
import { Link } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { usePlan } from "@/money/api";
import { Freshness } from "@/money/pots/Freshness";
import { Hero } from "@/money/pots/Hero";
import { MonthLine } from "@/money/pots/MonthLine";
import { PotsLine } from "@/money/pots/PotsLine";
import { SavingsDip } from "@/money/pots/SavingsDip";
import { Alerts } from "@/today/Alerts";
import { useToday } from "@/today/api";
import { LifeLine } from "@/today/LifeLine";
import { Spent } from "@/today/Spent";
import { WeekTicks } from "@/today/WeekTicks";

/** Today: the hero (Myself and Dates), Needs and Savings, the month in a sentence, freshness, the savings dip, what needs you, the week, the People nudge and the life line. */
export default function TodayPage() {
  const query = usePlan();
  const today = useToday();
  const plan = query.data;
  const bank = plan?.accounts.find((a) => a.role === "spending");
  const reserve = plan?.accounts.find((a) => a.account_id === plan.pots.savings.account_id);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      {query.error && (
        <Panel role="alert" className="text-body-md text-accent-red">
          Money didn't load: {query.error.message}
        </Panel>
      )}
      {plan && (
        <>
          <Hero plan={plan} rollover={<PersonalRollover />} />
          {plan.actions?.filter((action) => action.ledger?.kind === "card_bill").map((action) => (
            <Link key={action.ledger?.key} to="/money#transfers" className="flex flex-col gap-1 rounded-xl border p-4">
              <strong>{action.text}</strong>
              <span>Transfer in your bank, then record it in Money →</span>
            </Link>
          ))}
          <Spent plan={plan} />
          <PotsLine pots={plan.pots} />
          <MonthLine text={plan.month_line} />
          <Freshness account={bank} updatedAt={query.dataUpdatedAt} />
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
