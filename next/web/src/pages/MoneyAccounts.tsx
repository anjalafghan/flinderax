import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { EarmarkBar } from "@/money/EarmarkBar";
import { RecentMoves } from "@/money/reserve/RecentMoves";
import { SpareCard } from "@/money/reserve/SpareCard";
import { TransfersIn } from "@/money/reserve/TransfersIn";
import { StatementImport } from "@/money/StatementImport";
import { partlySeen, unseenByAccount, useMoves, usePlan } from "@/money/api";
import { useWants } from "@/money/wants/api";

/**
 * Money, Accounts: what each rupee in each account is for; then the reserve's cards (spare money and
 * its plan, money moved in to name, recent moves) and a statement import.
 */
export default function MoneyAccountsPage() {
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
          <section aria-labelledby="accounts-h" className="flex flex-col gap-3">
            <div className="flex flex-col gap-1">
              <h1 id="accounts-h" className="m-0 text-page-title text-foreground">
                Accounts
              </h1>
              <p className="m-0 text-body-sm text-muted-foreground">what each rupee is for</p>
            </div>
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
          <TransfersIn />
          <SpareCard />
          <RecentMoves />
          <StatementImport />
        </>
      )}
    </main>
  );
}
