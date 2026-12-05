import { Heart, Wallet } from "lucide-react";
import { Link } from "react-router-dom";

import { Header } from "@/components/layout/Header";
import { DatesPanel } from "@/components/feature/DatesPanel";
import { buttonClass } from "@/components/ui/button-class";
import { PageTitle } from "@/components/ui/page-title";

/**
 * Today for a partner who only came for Dates: no accounts, cards or income. Safe to Spend and the
 * card carousel would be empty for them, so the home is the date jar, with money as an opt-in.
 */
export function DatesHome({ partnerName }: { partnerName: string | null }) {
  return (
    <div className="flex min-h-[100dvh] w-full flex-col overflow-x-clip text-foreground">
      <Header />
      <main className="page stack flex-1">
        <PageTitle
          title={partnerName ? `You and ${partnerName}` : "Your dates"}
          sub="Pick something to do together, plan it, and keep the memory. Your date budget shows below once you spend on one."
          action={
            <Link to="/joy" className={buttonClass({ size: "lg" })}>
              <Heart className="h-5 w-5 fill-current" aria-hidden /> Open the jar
            </Link>
          }
        />

        <DatesPanel />

        <section aria-label="Money">
          <div className="glass flex items-start gap-3 rounded-2xl p-5">
            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[8px] bg-sky text-white">
              <Wallet className="h-[18px] w-[18px]" aria-hidden />
            </span>
            <div>
              <h2 className="headline m-0">Not tracking money here</h2>
              <p className="mt-0.5 text-[15px] text-muted-foreground">
                That's fine: Dates works on its own. If you want Safe to Spend
                and your cards too, add an account or a card.
              </p>
              <div className="mt-3 flex flex-wrap gap-5 text-[15px] font-medium">
                <Link to="/plan" className="text-tint">
                  Set up money
                </Link>
                <Link to="/cards/new" className="text-tint">
                  Add a card
                </Link>
              </div>
            </div>
          </div>
        </section>
      </main>
    </div>
  );
}
