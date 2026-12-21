import type { ReactNode } from "react";

import { PillLink } from "@/components/ui/panel";
import FixedPage from "@/money/fixed/FixedPage";
import GoalsPage from "@/money/goals/GoalsPage";
import PlanPage from "@/money/plan/PlanPage";

/** The frame of a page under Money: the page's own width, a way back, and a title when the page has none. */
function SubPage({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <div className="flex flex-wrap items-center justify-between gap-3">
        {title ? <h1 className="m-0 text-page-title text-foreground">{title}</h1> : <span />}
        <PillLink to="/money" className="min-h-11">
          Back to Money
        </PillLink>
      </div>
      {children}
    </main>
  );
}

/** `/money/fixed` (S5-R12): its own page title says what it is. */
export function MoneyFixedPage() {
  return (
    <SubPage>
      <FixedPage />
    </SubPage>
  );
}

/** `/money/goals`. */
export function MoneyGoalsPage() {
  return (
    <SubPage title="Goals">
      <GoalsPage />
    </SubPage>
  );
}

/** `/money/plan`: income and the money settings. */
export function MoneyPlanPage() {
  return (
    <SubPage title="Pay and settings">
      <PlanPage />
    </SubPage>
  );
}
