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
import type { DashboardSummary, MonthStep } from "@/services/types";
import { formatDay } from "@/utils/dates";
import { MorningBrief } from "@/components/feature/TodayGlance";
import { ForecastCard } from "@/components/feature/today/ForecastCard";
import { NetWorthTrend } from "@/components/feature/today/NetWorthTrend";
import { PlanSplit } from "@/components/feature/today/PlanSplit";
import { BalanceRadar } from "@/components/feature/today/BalanceRadar";
import { ComingUpTimeline } from "@/components/feature/today/ComingUpTimeline";
import { useLifeBalance } from "@/hooks/useLifeBalance";

/** Today keeps a finished savings move only on the day it was made; from the next day it lives on Money. */
function todaysSteps(data: DashboardSummary, today = localIsoDate()) {
  return (data.order ?? []).filter(
    (s) => !(s.key === "save" && s.status === "done" && data.saved_on && data.saved_on < today),
  );
}

/** The month's steps with a true share to show on their bars: what is left of the Dates and spending money. */
function stepProgress(data: DashboardSummary): Partial<Record<MonthStep["key"], number>> {
  const sp = data.spending;
  const share = (left: number, of: number) => (of > 0 ? (Math.max(0, left) / of) * 100 : 0);
  return {
    ...(sp.dates ? { dates: share(sp.dates.left_paise, sp.dates.allowance_paise) } : {}),
    ...(sp.tracked ? { spend: share(sp.left_paise, sp.allowance_paise) } : {}),
  };
}

/** The couple's chosen photo behind the safe-to-spend hero (web/public). */
const HERO_PHOTO = { url: "/hero-today.webp", title: "Us, in an auto's mirror" };

/**
 * Today's money, in the mockup's order: the hero, the morning brief beside the forecast, what to do,
 * net worth, the plan split / life in balance / pay period row, the month in order, and money moved.
 */
export function PlannerSummary({ together = false }: { together?: boolean }) {
  const { data, isLoading, isError, refetch } = useSummary();
  const balance = useLifeBalance();

  if (isLoading) {
    return <Skeleton className="h-80 rounded-card" label="Loading safe to spend" />;
  }
  if (isError || !data) {
    return (
      <div className="rounded-card border border-separator bg-card p-5 text-center text-body-md text-muted-foreground">
        Couldn't load your plan.{" "}
        <Button variant="link" className="h-auto p-0" onClick={() => refetch()}>
          Try again
        </Button>
      </div>
    );
  }

  if (isBlankSummary(data)) return <SetupCard summary={data} />;
  const steps = todaysSteps(data);

  return (
    <>
      <SafeToSpendHero summary={data} photo={HERO_PHOTO} />
      <div className="grid grid-cols-12 items-stretch gap-5 md:gap-6 [&>*]:col-span-12 [&>*:only-child]:lg:col-span-12">
        <MorningBrief together={together} balance={balance} className="lg:col-span-7" />
        <ForecastCard className="lg:col-span-5" />
      </div>
      <ActionList actions={data.actions} />
      <NetWorthTrend />
      <div className="grid items-stretch gap-5 md:grid-cols-3 md:gap-6">
        <PlanSplit steps={data.order ?? []} />
        <BalanceRadar axes={balance.axes} />
        <ComingUpTimeline summary={data} />
      </div>
      <MonthOrder
        steps={steps}
        progress={stepProgress(data)}
        note={`${steps.length} ${steps.length === 1 ? "step" : "steps"} · ${formatDay(data.period_start)} – ${formatDay(data.until)}`}
      />
      <TransfersIn />
      <SurplusCard />
    </>
  );
}
