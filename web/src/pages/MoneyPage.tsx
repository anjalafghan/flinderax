import { Header } from "@/components/layout/Header";
import { AnalyticsPanel } from "@/components/feature/AnalyticsPanel";
import { InsightsPanel } from "@/components/feature/InsightsPanel";
import { NetWorthPanel } from "@/components/feature/NetWorthPanel";
import { MoneyBento } from "@/components/feature/MoneyBento";
import { useDashboardHistory } from "@/hooks/usePlanner";
import { PageMain } from "@/components/layout/PageMain";

/** Money › Overview: net worth, where the money goes, and what needs a look. The sub-tabs lead to the rest. */
export default function MoneyPage() {
  const { data: history } = useDashboardHistory(12);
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
        {history && <NetWorthPanel months={history.months} />}
        <AnalyticsPanel />
        <InsightsPanel />
      </PageMain>
    </div>
  );
}
