import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { Panel, PillLink, SectionHead } from "@/components/ui/panel";
import { Bills } from "@/money/Bills";
import { DoThis } from "@/money/daily/DoThis";
import { MonthOrder } from "@/money/daily/MonthOrder";
import { PasteText } from "@/money/daily/PasteText";
import { UnreadTexts } from "@/money/daily/UnreadTexts";
import { DateGroups } from "@/money/DateGroups";
import { EarmarkBar } from "@/money/EarmarkBar";
import { Goals } from "@/money/Goals";
import { Headline } from "@/money/Headline";
import { Questions } from "@/money/Questions";
import { StatementImport } from "@/money/StatementImport";
import { Wants } from "@/money/wants/Wants";
import { useWants } from "@/money/wants/api";
import { partlySeen, unseenByAccount, useMoves, usePlan, useQuestions } from "@/money/api";

const NAV: [string, string][] = [
  ["/money/transactions", "Transactions"],
  ["/money/cards", "Cards"],
  ["/money/fixed", "Fixed payments"],
  ["/money/goals", "Goals"],
  ["/money/plan", "Pay and settings"],
];

/**
 * The Money place: safe to spend, links to its pages (Transactions, Cards, Fixed payments, Goals, Pay
 * and settings), unread texts, "Do this", the questions, "Was this one date?", each account's earmarks,
 * the month in order, goals, wants, bills, then a pasted text and a statement import.
 */
export default function MoneyPage() {
  const plan = usePlan();
  const moves = useMoves();
  const wants = useWants();
  const questions = useQuestions();
  const { hash } = useLocation();
  const ready = plan.data !== undefined;
  // Today's alerts link to an account or the questions here: bring it into view once it is drawn.
  useEffect(() => {
    if (ready && hash) document.getElementById(hash.slice(1))?.scrollIntoView?.({ block: "start" });
  }, [ready, hash, questions.data]);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      {plan.error && <Panel role="alert">{plan.error.message}</Panel>}
      {plan.data && (
        <>
          <Headline plan={plan.data} />
          <nav aria-label="Money pages" className="flex flex-wrap gap-2">
            {NAV.map(([to, label]) => (
              <PillLink key={to} to={to} className="min-h-11">
                {label}
              </PillLink>
            ))}
          </nav>
          <UnreadTexts />
          <DoThis plan={plan.data} />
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
          <MonthOrder steps={plan.data.order} />
          <Goals goals={plan.data.budget.goals} today={plan.data.today} />
          <Wants />
          <Bills upcoming={plan.data.upcoming} />
          <PasteText />
          <StatementImport />
        </>
      )}
    </main>
  );
}
