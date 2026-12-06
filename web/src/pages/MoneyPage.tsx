import { Header } from "@/components/layout/Header";
import { AnalyticsPanel } from "@/components/feature/AnalyticsPanel";
import { InsightsPanel } from "@/components/feature/InsightsPanel";
import { NetWorthPanel } from "@/components/feature/NetWorthPanel";
import { MoneyBento } from "@/components/feature/MoneyBento";
import { useDashboardHistory, useSummary } from "@/hooks/usePlanner";
import { MonthOrder } from "@/components/feature/MonthOrder";
import { PageMain } from "@/components/layout/PageMain";

/** Money › Overview: net worth, where the money goes, and what needs a look. The sub-tabs lead to the rest. */
export default function MoneyPage() {
  const { data: history } = useDashboardHistory(12);
  const { data: summary } = useSummary();
  // This pay period's savings move, once it is made: Today shows it for that day only.
  const saved = (summary?.order ?? []).filter((s) => s.key === "save" && s.status === "done");
  return (
    <div className="min-h-screen text-foreground">
      <Header />
      <PageMain className="page stack">
        <div>
          <h1 className="page-title">Money</h1>
          <p className="page-sub">
            How the household is doing, from your statements and balances.
          </p>
        </div>
        <MoneyBento />
        <MonthOrder steps={saved} title="Saved this pay period" numbered={false} />
        {history && <NetWorthPanel months={history.months} />}
        <AnalyticsPanel />
        <InsightsPanel />
      </PageMain>
    </div>
  );
}
