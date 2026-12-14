import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { Panel, PillLink, SectionHead } from "@/components/ui/panel";
import { Bills } from "@/money/Bills";
import { DateGroups } from "@/money/DateGroups";
import { EarmarkBar } from "@/money/EarmarkBar";
import { Goals } from "@/money/Goals";
import { Headline } from "@/money/Headline";
import { Questions } from "@/money/Questions";
import { StatementImport } from "@/money/StatementImport";
import { Wants } from "@/money/wants/Wants";
import { useWants } from "@/money/wants/api";
import { partlySeen, unseenByAccount, useMoves, usePlan } from "@/money/api";

/**
 * The Money place: safe to spend, links to Transactions and Cards, the questions, "Was this one date?",
 * each account's earmarks, goals, wants, bills, then a statement import.
 */
export default function MoneyPage() {
  const plan = usePlan();
  const moves = useMoves();
  const wants = useWants();
  const { hash } = useLocation();
  const ready = plan.data !== undefined;
  // Today's red line links to an account here: bring it into view once it is drawn.
  useEffect(() => {
    if (ready && hash) document.getElementById(hash.slice(1))?.scrollIntoView?.({ block: "start" });
  }, [ready, hash]);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      {plan.error && <Panel role="alert">{plan.error.message}</Panel>}
      {plan.data && (
        <>
          <Headline plan={plan.data} />
          <nav aria-label="Money pages" className="flex flex-wrap gap-2">
            <PillLink to="/money/transactions">Transactions</PillLink>
            <PillLink to="/money/cards">Cards</PillLink>
          </nav>
          <Questions />
          <DateGroups />
          <section aria-labelledby="accounts-h" className="flex flex-col gap-3">
            <SectionHead id="accounts-h" title="Accounts" note="what each rupee is for" />
            {plan.data.accounts.map((a) => (
              <EarmarkBar
                key={a.account_id}
                account={a}
                unseenPaise={unseenByAccount(moves.data)[a.account_id] ?? 0}
                partlySeen={partlySeen(moves.data, a.account_id)}
                envelopes={wants.data?.envelopes}
              />
            ))}
          </section>
          <Goals goals={plan.data.budget.goals} today={plan.data.today} />
          <Wants />
          <Bills upcoming={plan.data.upcoming} />
          <StatementImport />
        </>
      )}
    </main>
  );
}
