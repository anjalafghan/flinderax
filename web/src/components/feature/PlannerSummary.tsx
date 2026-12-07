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
import { ForecastCard } from "@/components/feature/today/ForecastCard";
import { NetWorthTrend } from "@/components/feature/today/NetWorthTrend";
import { PlanSplit } from "@/components/feature/today/PlanSplit";
import { BalanceRadar } from "@/components/feature/today/BalanceRadar";
import { ComingUpTimeline } from "@/components/feature/today/ComingUpTimeline";
import { useHeroPhoto } from "@/components/feature/today/useHeroPhoto";
import { useLifeBalance } from "@/hooks/useLifeBalance";

/** Today keeps a finished savings move only on the day it was made; from the next day it lives on Money. */
function todaysSteps(data: DashboardSummary, today = localIsoDate()) {
  return (data.order ?? []).filter(
    (s) => !(s.key === "save" && s.status === "done" && data.saved_on && data.saved_on < today),
  );
}

/** The home-screen block, kept clean: the number and what to do. The working lives on /working. */
export function PlannerSummary({ together = false }: { together?: boolean }) {
  const { data, isLoading, isError, refetch } = useSummary();
  const photo = useHeroPhoto(together);
  const { axes } = useLifeBalance();

  if (isLoading) {
    return (
      <Skeleton className="h-80 rounded-2xl" label="Loading safe to spend" />
    );
  }
  if (isError || !data) {
    return (
      <div className="rounded-2xl border border-separator bg-card p-5 text-center text-[14px] text-muted-foreground">
        Couldn't load your plan.{" "}
        <Button variant="link" className="h-auto p-0" onClick={() => refetch()}>
          Try again
        </Button>
      </div>
    );
  }

  if (isBlankSummary(data)) return <SetupCard summary={data} />;

  return (
    <div className="flex flex-col gap-4 md:gap-6">
      <SafeToSpendHero summary={data} photo={photo} />
      <div className="grid items-start gap-4 md:gap-6 lg:grid-cols-12 [&>*:only-child]:lg:col-span-12">
        <div className="lg:col-span-7">
          <ActionList actions={data.actions} />
        </div>
        <ForecastCard safePaise={data.safe_to_spend_paise} className="lg:col-span-5" />
      </div>
      <NetWorthTrend />
      <div className="grid items-stretch gap-4 md:grid-cols-2 md:gap-6 lg:grid-cols-3">
        <PlanSplit steps={data.order ?? []} />
        <BalanceRadar axes={axes} />
        <ComingUpTimeline summary={data} className="md:col-span-2 lg:col-span-1" />
      </div>
      <MonthOrder steps={todaysSteps(data)} />
      <SurplusCard />
      <TransfersIn />
    </div>
  );
}
