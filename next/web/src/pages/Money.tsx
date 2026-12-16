import { Navigate, useLocation } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { DoThis } from "@/money/daily/DoThis";
import { MonthOrder } from "@/money/daily/MonthOrder";
import { PasteText } from "@/money/daily/PasteText";
import { UnreadTexts } from "@/money/daily/UnreadTexts";
import { DateGroups } from "@/money/DateGroups";
import { Headline } from "@/money/Headline";
import { Questions } from "@/money/Questions";
import { usePlan } from "@/money/api";

/**
 * Money, Overview: safe to spend, unread texts, "Do this", the questions, "Was this one date?", the
 * month in order and a pasted text. The accounts are on Accounts, the budget on Budget; a link to
 * `/money#account-{id}` (older ones) is sent on to Accounts.
 */
export default function MoneyPage() {
  const plan = usePlan();
  const { hash } = useLocation();
  if (hash.startsWith("#account-")) return <Navigate to={`/money/accounts${hash}`} replace />;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      {plan.error && <Panel role="alert">{plan.error.message}</Panel>}
      {plan.data && (
        <>
          <Headline plan={plan.data} />
          <UnreadTexts />
          <DoThis plan={plan.data} />
          <Questions />
          <DateGroups />
          <MonthOrder steps={plan.data.order} />
          <PasteText />
        </>
      )}
    </main>
  );
}
