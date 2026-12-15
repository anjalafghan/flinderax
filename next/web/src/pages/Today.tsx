import { Link } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { usePlan } from "@/money/api";
import { inr } from "@/money/format";
import { Freshness } from "@/money/pots/Freshness";
import { Hero } from "@/money/pots/Hero";
import { MonthLine } from "@/money/pots/MonthLine";
import { PotsLine } from "@/money/pots/PotsLine";
import { SavingsDip } from "@/money/pots/SavingsDip";
import { Placeholder } from "./Placeholder";

/** Today: the hero (Myself and Dates), Needs and Savings, the month in a sentence, freshness, the savings dip, gaps. */
export default function TodayPage() {
  const query = usePlan();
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
          <Hero plan={plan} />
          <PotsLine pots={plan.pots} />
          <MonthLine text={plan.month_line} />
          <Freshness account={bank} updatedAt={query.dataUpdatedAt} />
          <SavingsDip savings={plan.pots.savings} accountName={reserve?.name ?? "Savings"} />
          {plan.accounts
            .filter((a) => a.gap && !(a.account_id === plan.pots.savings.account_id && plan.pots.savings.short_paise === 0))
            .map((a) => (
              <Link key={a.account_id} to={`/money#account-${a.account_id}`} viewTransition className="inline-flex min-h-11 items-center text-body-md font-semibold text-accent-red underline-offset-2 hover:underline">
                {a.name} is {inr(a.account_id === plan.pots.savings.account_id ? plan.pots.savings.short_paise : a.gap!.paise)} short
              </Link>
            ))}
        </>
      )}
      <Placeholder place="Today" embedded />
    </main>
  );
}
