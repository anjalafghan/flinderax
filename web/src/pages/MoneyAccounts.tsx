import { CardsSkeleton } from "@/components/ui/skeleton";
import { useEffect } from "react";
import { Link, useLocation } from "react-router-dom";

import { buttonClass } from "@/components/ui/button-class";
import { Panel } from "@/components/ui/panel";
import { EarmarkBar } from "@/money/EarmarkBar";
import { RecentMoves } from "@/money/reserve/RecentMoves";
import { SpareCard } from "@/money/reserve/SpareCard";
import { TransfersIn } from "@/money/reserve/TransfersIn";
import { StatementImport } from "@/money/StatementImport";
import { AccountsSection } from "@/money/plan/AccountsSection";
import { partlySeen, useMoves, usePlan, useUnseen } from "@/money/api";
import { useWants } from "@/money/wants/api";

/**
 * Money, Accounts: what each rupee in each account is for; adding and editing an account; then the
 * reserve's cards (spare money and its plan, money moved in to name, recent moves) and a statement import.
 */
export default function MoneyAccountsPage() {
  const plan = usePlan();
  const moves = useMoves();
  const unseen = useUnseen();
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
      {plan.isPending && <CardsSkeleton label="Loading your accounts" />}
      {plan.data && (
        <>
          <section aria-labelledby="accounts-h" className="flex flex-col gap-3">
            <div className="flex flex-wrap items-end justify-between gap-x-4 gap-y-2">
              <div className="flex flex-col gap-1">
                <h1 id="accounts-h" className="m-0 text-page-title text-foreground">
                  Accounts
                </h1>
                <p className="m-0 text-body-sm text-muted-foreground">what each rupee is for</p>
              </div>
              <Link to="#new-account" className={buttonClass({ variant: "outline", size: "sm" })}>
                Add an account
              </Link>
            </div>
            {plan.data.accounts.map((a) => (
              <EarmarkBar
                key={a.account_id}
                account={a}
                unseenPaise={unseen.data?.accounts.find((u) => u.account_id === a.account_id)?.unseen_paise ?? 0}
                partlySeen={partlySeen(moves.data, a.account_id)}
                envelopes={wants.data?.envelopes}
              />
            ))}
          </section>
          <AccountsSection />
          <TransfersIn />
          <SpareCard />
          <RecentMoves />
          <StatementImport />
        </>
      )}
    </main>
  );
}
