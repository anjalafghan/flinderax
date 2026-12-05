import { Navigate, useParams } from "react-router-dom";

import { Header } from "@/components/layout/Header";
import { WeddingBudget } from "@/components/feature/WeddingBudget";
import { PageTitle } from "@/components/ui/page-title";
import { PageMain } from "@/components/layout/PageMain";

/** The budget under a shared goal: items by category, their payments and one verdict. */
export default function WeddingPage() {
  const { goalId } = useParams();
  if (!goalId) return <Navigate to="/" replace />;
  return (
    <div className="flex min-h-screen flex-col">
      <Header />
      <PageMain className="page page-narrow stack">
        <PageTitle
          title="Wedding budget"
          sub="What each part costs, what is paid, and whether you can make the next payment."
        />
        <WeddingBudget goalId={goalId} />
      </PageMain>
    </div>
  );
}
