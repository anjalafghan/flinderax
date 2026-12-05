import { Header } from "@/components/layout/Header";
import { MonthClosePanel } from "@/components/feature/MonthClosePanel";
import { TaxPanel } from "@/components/feature/TaxPanel";
import { AnalysesPanel } from "@/components/feature/AnalysesPanel";
import { PageMain } from "@/components/layout/PageMain";
import { ReviewBento } from "@/components/feature/ReviewBento";

export default function ReviewPage() {
  return (
    <div className="min-h-screen text-foreground">
      <Header />
      <PageMain className="page page-narrow">
        <div className="mb-6 md:mb-8">
          <h1 className="page-title">Review</h1>
          <p className="page-sub">
            How last month went, and where your tax stands.
          </p>
        </div>
        <div className="stack">
          <ReviewBento />
          <MonthClosePanel />
          <TaxPanel />
          <AnalysesPanel />
        </div>
      </PageMain>
    </div>
  );
}
