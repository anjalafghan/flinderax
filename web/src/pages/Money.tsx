import { Evidence } from "@/money/pots/Evidence";
import { Locations } from "@/money/pots/Overview";
import { HouseholdBalance } from "@/money/Groceries";
import { PersonalRollover } from "@/money/PersonalRollover";
import { SharedFunding } from "@/money/SharedFunding";
import { Navigate, useLocation } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { DailyFocus } from "@/money/daily/DailyFocus";
import { DoThis } from "@/money/daily/DoThis";
import { MonthOrder } from "@/money/daily/MonthOrder";
import { PasteText } from "@/money/daily/PasteText";
import { UnreadTexts } from "@/money/daily/UnreadTexts";
import { DateGroups } from "@/money/DateGroups";
import { Headline } from "@/money/Headline";
import { MoneyIn } from "@/money/MoneyIn";
import { Questions } from "@/money/Questions";
import { useScrollToHashOnce } from "@/money/scrollToHash";
import { usePlan, useQuestions } from "@/money/api";
import { useUnread } from "@/money/daily/api";

/** Keep next steps directly under the balance and the older account links working. */
export default function MoneyPage() {
  const plan = usePlan();
  const questions = useQuestions();
  const unread = useUnread();
  const { hash } = useLocation();
  // Today's alerts link to the questions or the texts here: bring it into view once it is drawn.
  useScrollToHashOnce(plan.data ? hash : "", [questions.data, unread.data]);
  if (hash.startsWith("#account-")) return <Navigate to={`/money/accounts${hash}`} replace />;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-4 px-4 py-4 md:gap-6 md:px-8 md:py-8">
      {plan.error && <Panel role="alert">{plan.error.message}</Panel>}
      {plan.data && (
        <>
          <Headline plan={plan.data} />
          <DailyFocus plan={plan.data} />
          <DoThis plan={plan.data} />
          <SharedFunding />
          <Evidence plan={plan.data} />
          <PersonalRollover />
          <HouseholdBalance />
          <UnreadTexts />
          <MoneyIn plan={plan.data} />
          <Questions />
          <DateGroups />
          <Locations plan={plan.data} />
          <MonthOrder steps={plan.data.order} />
          <PasteText />
        </>
      )}
    </main>
  );
}
