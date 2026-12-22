import { CardsSkeleton } from "@/components/ui/skeleton";
import { CalendarTargets } from "@/money/CalendarTargets";
import { Panel, PillLink } from "@/components/ui/panel";
import { BillsPanel } from "@/money/bills/BillsPanel";
import { Goals } from "@/money/Goals";
import { Wants } from "@/money/wants/Wants";
import { usePlan } from "@/money/api";

const PAGES: [string, string][] = [
  ["/money/planning", "Financial review"],
  ["/money/fixed", "Fixed payments"],
  ["/money/goals", "Goals"],
  ["/money/plan", "Pay and settings"],
];

/** Money, Budget: goals, wants (with "Can I afford it?") and bills, and the pages that set them up. */
export default function MoneyBudgetPage() {
  const plan = usePlan();
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <h1 className="m-0 text-page-title text-foreground">Budget</h1>
      <nav aria-label="Set up the budget" className="flex flex-wrap gap-2">
        {PAGES.map(([to, label]) => (
          <PillLink key={to} to={to} className="min-h-11">
            {label}
          </PillLink>
        ))}
      </nav>
      {plan.error && <Panel role="alert">{plan.error.message}</Panel>}
      {plan.isPending && <CardsSkeleton label="Loading your budget" />}
      {plan.data && (
        <>
          <Goals goals={plan.data.budget.goals} today={plan.data.today} funding={plan.data.funding} />
          <Wants />
          <BillsPanel />
          <CalendarTargets />
        </>
      )}
    </main>
  );
}
