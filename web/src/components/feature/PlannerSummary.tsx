import { useSummary } from "@/hooks/usePlanner";
import { SafeToSpendHero } from "@/components/feature/SafeToSpendHero";
import { ActionList } from "@/components/feature/ActionList";
import { TransfersIn } from "@/components/feature/TransfersIn";
import { MonthOrder } from "@/components/feature/MonthOrder";
import { SurplusCard } from "@/components/feature/SurplusCard";
import { Button } from "@/components/ui/button";
import { SetupCard } from "@/components/feature/SetupCard";
import { isBlankSummary } from "@/utils/setup";
import { Skeleton } from "@/components/ui/skeleton";
import { localIsoDate } from "@/utils/planner";
import type { DashboardSummary } from "@/services/types";

/** Today keeps a finished savings move only on the day it was made; from the next day it lives on Money. */
function todaysSteps(data: DashboardSummary, today = localIsoDate()) {
  return (data.order ?? []).filter(
    (s) => !(s.key === "save" && s.status === "done" && data.saved_on && data.saved_on < today),
  );
}

/** The home-screen block, kept clean: the number and what to do. The working lives on /working. */
export function PlannerSummary() {
  const { data, isLoading, isError, refetch } = useSummary();

  if (isLoading) {
    return (
      <Skeleton className="h-48 rounded-2xl" label="Loading safe to spend" />
    );
  }
  if (isError || !data) {
    return (
      <div className="glass rounded-2xl p-5 text-center text-[15px] text-muted-foreground">
        Couldn't load your plan.{" "}
        <Button variant="link" className="h-auto p-0" onClick={() => refetch()}>
          Try again
        </Button>
      </div>
    );
  }

  if (isBlankSummary(data)) return <SetupCard summary={data} />;

  return (
    <div className="space-y-6">
      <SafeToSpendHero summary={data} />
      <ActionList actions={data.actions} />
      <MonthOrder steps={todaysSteps(data)} />
      <SurplusCard />
      <TransfersIn />
    </div>
  );
}
