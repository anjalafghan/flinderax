import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";

import { Header } from "@/components/layout/Header";
import { CoupleGoalsCard } from "@/components/feature/CoupleGoalsCard";
import { PlannerSummary } from "@/components/feature/PlannerSummary";
import { InsightsNudge } from "@/components/feature/InsightsPanel";
import { CheckInCard } from "@/components/feature/CheckInCard";
import { DatesHome } from "@/components/feature/DatesHome";
import { TodayGlance } from "@/components/feature/TodayGlance";
import { SectionHead } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { LifeBalance } from "@/components/feature/LifeBalance";
import { CatchUpNudge } from "@/components/feature/CatchUpNudge";
import { getCouple, keys as joyKeys } from "@/joy/api";
import { PageMain } from "@/components/layout/PageMain";

/** The things people come to Today to do, as four tiles. */
const SHORTCUTS: { to: string; label: string; hint: string; short: string }[] = [
  { to: "/spending", label: "Log spending", hint: "Paste a bank text, upload or add by hand", short: "Paste or add" },
  { to: "/plan#afford", label: "Can we afford it?", hint: "Check before you buy", short: "Check first" },
  { to: "/spending/sort", label: "Sort new payees", hint: "Give each one a category once", short: "Categorise once" },
  { to: "/joy", label: "Plan a date", hint: "Draw a slip for this week", short: "Draw a slip" },
];

function Shortcuts({ className }: { className?: string }) {
  return (
    <section
      aria-labelledby="shortcuts-h"
      className={cn("flex flex-col justify-between gap-2.5 md:gap-4 md:rounded-card md:border md:border-separator md:bg-card md:p-6", className)}
    >
      <SectionHead id="shortcuts-h" title="Shortcuts" note={<span className="max-md:hidden">4 quick actions</span>} />
      <nav aria-label="Quick actions">
        <ul className="m-0 grid list-none grid-cols-2 gap-2.5 p-0 md:gap-3">
          {SHORTCUTS.map((a) => (
            <li key={a.label} className="min-w-0">
              <Link
                to={a.to}
                viewTransition
                className="flex h-full flex-col gap-0.5 rounded-input border border-separator bg-card p-3 text-foreground no-underline transition-colors duration-180 ease-state hover:border-foreground md:gap-1 md:bg-raised md:p-4"
              >
                <span className="text-label-md">{a.label}</span>
                <span className="text-body-sm text-muted-foreground">
                  <span className="md:hidden">{a.short}</span>
                  <span className="max-md:hidden">{a.hint}</span>
                </span>
              </Link>
            </li>
          ))}
        </ul>
      </nav>
    </section>
  );
}

/**
 * Today, in the mockup's order (docs/design.md): the safe-to-spend hero, the brief and forecast, net
 * worth, the plan / balance / pay period row, the month in order, money moved, the pillars, at a
 * glance, and our goals beside the shortcuts. Nudges (a refund overdue, a catch-up, the quarterly
 * check-in) appear only when they have something to say.
 */
function MoneyDashboard({ together }: { together: boolean }) {
  return (
    <div className="flex min-h-[100dvh] w-full flex-col overflow-x-clip text-foreground">
      <Header />
      <PageMain className="page flex flex-1 flex-col gap-5 md:gap-8">
        <PlannerSummary together={together} />
        <LifeBalance />
        <InsightsNudge refundsOnly />
        <CatchUpNudge />
        <CheckInCard dueOnly />
        <TodayGlance together={together} />
        <div className="grid grid-cols-12 items-stretch gap-5 md:gap-6 [&>*]:col-span-12 [&>*:only-child]:lg:col-span-12">
          <CoupleGoalsCard className="lg:col-span-5" />
          <Shortcuts className="lg:col-span-7" />
        </div>
      </PageMain>
    </div>
  );
}

/** Today. A partner who is in a couple but has entered no money gets the Dates home instead. */
export default function DashboardPage() {
  const { data: couple, isLoading } = useQuery({
    queryKey: joyKeys.couple,
    queryFn: getCouple,
    retry: 1,
  });
  // Wait for the answer so a Dates-only partner never sees the empty money screen flash by.
  if (isLoading) return <div className="min-h-[100dvh]" aria-busy="true" />;
  if (couple?.in_couple && !couple.uses_money)
    return <DatesHome partnerName={couple.partner_name} />;
  return <MoneyDashboard together={!!couple?.in_couple} />;
}
