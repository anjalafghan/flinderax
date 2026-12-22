import { CardsSkeleton } from "@/components/ui/skeleton";
import { Evidence } from "@/money/pots/Evidence";
import { Locations } from "@/money/pots/Overview";
import { HouseholdBalance } from "@/money/Groceries";
import { PersonalRollover } from "@/money/PersonalRollover";
import { SharedFunding } from "@/money/SharedFunding";
import { Navigate, useLocation } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { DoThis } from "@/money/daily/DoThis";
import { MonthOrder } from "@/money/daily/MonthOrder";
import { PasteText } from "@/money/daily/PasteText";
import { UnreadTexts } from "@/money/daily/UnreadTexts";
import { DateGroups } from "@/money/DateGroups";
import { Headline } from "@/money/Headline";
import { MoneyIn } from "@/money/MoneyIn";
import { Duplicates } from "@/money/Duplicates";
import { Questions } from "@/money/Questions";
import { useScrollToHashOnce } from "@/money/scrollToHash";
import { useDuplicates, usePlan, useQuestions } from "@/money/api";
import { useUnread } from "@/money/daily/api";

/** The balance, what to do, what to answer, then the records. Today carries the daily check, so it is not repeated here. */
export default function MoneyPage() {
  const plan = usePlan();
  const questions = useQuestions();
  const unread = useUnread();
  const duplicates = useDuplicates();
  const { hash } = useLocation();
  // Today's alerts link to the questions or the texts here: bring it into view once it is drawn.
  useScrollToHashOnce(plan.data ? hash : "", [questions.data, unread.data, duplicates.data]);
  if (hash.startsWith("#account-")) return <Navigate to={`/money/accounts${hash}`} replace />;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-4 px-4 py-4 md:gap-6 md:px-8 md:py-8">
      {plan.error && <Panel role="alert">{plan.error.message}</Panel>}
      {plan.isPending && <CardsSkeleton label="Loading your money" />}
      {plan.data && (
        <>
          <Headline plan={plan.data} />
          <DoThis plan={plan.data} />
          <PasteText />
          <MoneyIn plan={plan.data} />
          <Questions />
          <Duplicates />
          <DateGroups />
          <UnreadTexts />
          <Evidence plan={plan.data} />
          <SharedFunding />
          <PersonalRollover />
          <HouseholdBalance />
          <Locations plan={plan.data} />
          <MonthOrder steps={plan.data.order} />
        </>
      )}
    </main>
  );
}
