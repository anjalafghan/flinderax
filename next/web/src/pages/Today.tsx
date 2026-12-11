import { Link } from "react-router-dom";

import { Eyebrow, Panel } from "@/components/ui/panel";
import { HowLine } from "@/money/HowLine";
import { usePlan } from "@/money/api";
import { inr, shortDate } from "@/money/format";
import { Placeholder } from "./Placeholder";

/** Today: one card, what is left to spend this period (and any gap, in red); the rest is Stage 5. */
export default function TodayPage() {
  const query = usePlan();
  const plan = query.data;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      {query.error && (
        <Panel role="alert" className="text-body-md text-accent-red">
          Money didn't load: {query.error.message}
        </Panel>
      )}
      {plan && (
        <Panel aria-labelledby="left-h" className="surface-enter flex flex-col gap-2">
          <Eyebrow dot="emerald">Money</Eyebrow>
          <h1 id="left-h" className="m-0 text-section-title text-foreground">
            Left to spend this period
          </h1>
          <p className="m-0 font-metric text-metric-xl font-bold tabular-nums text-foreground">{inr(plan.safe_to_spend.paise)}</p>
          <HowLine how={plan.safe_to_spend.how} />
          <p className="m-0 text-body-sm text-muted-foreground">until {shortDate(plan.period.until)}, payday</p>
          {plan.accounts
            .filter((a) => a.gap)
            .map((a) => (
              <Link key={a.account_id} to={`/money#account-${a.account_id}`} viewTransition className="text-body-md font-semibold text-accent-red underline-offset-2 hover:underline">
                {a.name} is {inr(a.gap!.paise)} short
              </Link>
            ))}
        </Panel>
      )}
      <Placeholder place="Today" embedded />
    </main>
  );
}
