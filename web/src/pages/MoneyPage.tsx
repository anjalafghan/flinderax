import { Header } from "@/components/layout/Header";
import { AnalyticsPanel } from "@/components/feature/AnalyticsPanel";
import { InsightsPanel } from "@/components/feature/InsightsPanel";
import { NetWorthPanel, SavedPanel } from "@/components/feature/NetWorthPanel";
import { MoneyBento } from "@/components/feature/MoneyBento";
import { useDashboardHistory, useSummary } from "@/hooks/usePlanner";
import { PageMain } from "@/components/layout/PageMain";
import { formatDay } from "@/utils/dates";
import { formatINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";

/** Money › Overview: net worth, where the money goes, and what needs a look. The sub-tabs lead to the rest. */
export default function MoneyPage() {
  const { data: history } = useDashboardHistory(12);
  const { data: summary } = useSummary();
  const ready = summary && !isBlankSummary(summary) ? summary : null;
  // This pay period's savings move, once it is made.
  const save = ready?.order.find((s) => s.key === "save" && s.status === "done");
  return (
    <div className="min-h-screen text-foreground">
      <Header />
      <PageMain className="page flex flex-col gap-5 md:gap-8">
        <section aria-labelledby="money-h" className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 id="money-h" className="m-0 text-balance text-section-title text-foreground md:text-hero-title">
              How the household is doing
            </h1>
            <p className="m-0 mt-1 text-body-md text-muted-foreground">
              From your statements and balances
              {ready && ` · ${formatDay(ready.period_start)} to ${formatDay(ready.until)}`}
            </p>
          </div>
          {save && (
            <span className="inline-flex items-center gap-2 rounded-pill border border-separator bg-card px-3.5 py-1.5 text-label-sm text-foreground">
              <span aria-hidden className="h-1.5 w-1.5 rounded-pill bg-accent-emerald" />
              Saved this pay period: {formatINR(save.amount_paise)} · Done
            </span>
          )}
        </section>
        <MoneyBento />
        <div className="grid grid-cols-12 items-stretch gap-4 md:gap-6">
          {ready && save && <SavedPanel summary={ready} className="col-span-12 lg:col-span-5" />}
          {history && (
            <NetWorthPanel months={history.months} className={save ? "col-span-12 lg:col-span-7" : "col-span-12"} />
          )}
        </div>
        <AnalyticsPanel />
        <InsightsPanel />
      </PageMain>
    </div>
  );
}
