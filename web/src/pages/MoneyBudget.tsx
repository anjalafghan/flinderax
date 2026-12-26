import { useState } from "react";
import { useLocation } from "react-router-dom";

import { Button } from "@/components/ui/button";
import { Panel, PillLink } from "@/components/ui/panel";
import { Sheet } from "@/components/ui/sheet";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { toast } from "@/components/ui/toast";
import { usePlan } from "@/money/api";
import { useBillsOverview } from "@/money/bills/api";
import { BillsPanel } from "@/money/bills/BillsPanel";
import { CalendarTargets } from "@/money/CalendarTargets";
import { PartsNav } from "@/money/PartsNav";
import { useCommitments } from "@/money/fixed/api";
import { FixedPayments } from "@/money/fixed/FixedPayments";
import { useGoals } from "@/money/goals/api";
import { GoalsSection } from "@/money/goals/GoalsSection";
import { useIncomes, useSettings } from "@/money/plan/api";
import { PaySection } from "@/money/plan/PaySection";
import { Editor } from "@/money/planning/Editor";
import { usePlanning } from "@/money/planning/usePlanning";
import { useScrollToHashOnce } from "@/money/scrollToHash";
import { useWants } from "@/money/wants/api";
import { Wants } from "@/money/wants/Wants";

const PARTS = [
  ["goals", "Goals"],
  ["wants", "Wants"],
  ["bills", "Bills"],
  ["fixed", "Fixed payments"],
  ["pay", "Pay and settings"],
  ["months", "Next 12 months"],
] as const;

/** What the financial review assumes, opened from here in the sheet. */
function Assumptions({ onDone }: { onDone: () => void }) {
  const { data, error } = usePlanning();
  return (
    <Sheet title="Assumptions" onClose={onDone}>
      {error && <p role="alert" className="m-0 text-body-sm text-accent-red">{error.message}</p>}
      {!data && !error && <CardsSkeleton label="Loading the assumptions" rows={[4]} />}
      {data && (
        <Editor
          initial={data}
          close={(saved) => {
            if (saved) toast.success("Saved");
            onDone();
          }}
        />
      )}
    </Sheet>
  );
}

/** An old address (`/money/goals`) or a link to a part: go there once what is above it has its height. */
function useOpenAtPart() {
  const { hash } = useLocation();
  const parts = [useGoals(), useWants(), useBillsOverview(), useCommitments(), useIncomes(), useSettings()];
  const settled = parts.every((q) => !q.isPending);
  useScrollToHashOnce(settled ? hash : "", [settled]);
}

/** Money, Budget: goals, wants (with "Can I afford it?"), bills and fixed payments, pay and settings, targets. */
export default function MoneyBudgetPage() {
  const plan = usePlan();
  const [assuming, setAssuming] = useState(false);
  useOpenAtPart();
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-8 px-4 py-6 md:px-8 md:py-8">
      <div className="flex flex-col gap-4">
        <h1 className="m-0 text-page-title text-foreground">Budget</h1>
        <div className="flex flex-wrap gap-2">
          <PillLink to="/money/planning" className="min-h-11">
            Financial review
          </PillLink>
          <Button variant="outline" className="min-h-11" aria-haspopup="dialog" onClick={() => setAssuming(true)}>
            Assumptions
          </Button>
        </div>
      </div>
      <PartsNav label="Parts of the budget" parts={PARTS} />
      {plan.error && <Panel role="alert">{plan.error.message}</Panel>}
      <GoalsSection />
      <div id="wants" className="scroll-mt-32">
        <Wants />
      </div>
      <BillsPanel />
      <FixedPayments />
      <PaySection />
      <div id="months" className="scroll-mt-32">
        <CalendarTargets />
      </div>
      {assuming && <Assumptions onDone={() => setAssuming(false)} />}
    </main>
  );
}
