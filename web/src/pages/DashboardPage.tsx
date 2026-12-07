import { useQuery } from "@tanstack/react-query";
import { ArrowUpRight, CircleHelp, Heart, ListFilter, Plus, type LucideIcon } from "lucide-react";
import { Link } from "react-router-dom";

import { Header } from "@/components/layout/Header";
import { CoupleGoalsCard } from "@/components/feature/CoupleGoalsCard";
import { ComingUpCard } from "@/components/feature/ComingUpCard";
import { PlannerSummary } from "@/components/feature/PlannerSummary";
import { InsightsNudge } from "@/components/feature/InsightsPanel";
import { CheckInCard } from "@/components/feature/CheckInCard";
import { DatesHome } from "@/components/feature/DatesHome";
import { TodayGlance, TodayGreeting } from "@/components/feature/TodayGlance";
import { LifeBalance } from "@/components/feature/LifeBalance";
import { CatchUpNudge } from "@/components/feature/CatchUpNudge";
import { getCouple, keys as joyKeys } from "@/joy/api";
import { PageMain } from "@/components/layout/PageMain";

/** The things people come to Today to do, as a row of tiles. */
const SHORTCUTS: { to: string; label: string; hint: string; icon: LucideIcon; dot: string }[] = [
  { to: "/spending", label: "Log spending", hint: "Paste a bank text, upload or add by hand", icon: Plus, dot: "bg-accent-red" },
  { to: "/plan#afford", label: "Can we afford it?", hint: "Check before you buy", icon: CircleHelp, dot: "bg-accent-blue" },
  { to: "/spending/sort", label: "Sort new payees", hint: "Give each one a category once", icon: ListFilter, dot: "bg-accent-amber" },
  { to: "/joy", label: "Plan a date", hint: "Draw a slip for this week", icon: Heart, dot: "bg-blush" },
];

function Shortcuts() {
  return (
    <section aria-labelledby="shortcuts-h">
      <h2 id="shortcuts-h" className="section-head">
        Shortcuts
      </h2>
      <nav aria-label="Quick actions">
        <ul className="m-0 grid list-none grid-cols-2 gap-3 p-0 md:gap-4 lg:grid-cols-4">
          {SHORTCUTS.map((a) => (
            <li key={a.label} className="min-w-0">
              <Link
                to={a.to}
                viewTransition
                className="group flex h-full flex-col gap-4 rounded-2xl border border-separator bg-card p-4 text-foreground no-underline transition-colors hover:border-foreground md:p-5"
              >
                <span className="flex items-center justify-between">
                  <span aria-hidden className="relative flex h-9 w-9 items-center justify-center rounded-xl border border-separator bg-raised">
                    <a.icon className="h-[18px] w-[18px]" strokeWidth={1.8} />
                    <span className={`absolute -right-0.5 -top-0.5 h-2 w-2 rounded-full ring-2 ring-card ${a.dot}`} />
                  </span>
                  <ArrowUpRight className="h-4 w-4 text-muted-foreground transition-transform group-hover:-translate-y-0.5 group-hover:translate-x-0.5" aria-hidden />
                </span>
                <span className="flex min-w-0 flex-col gap-0.5">
                  <span className="text-[14px] font-semibold">{a.label}</span>
                  <span className="text-[12px] leading-4 text-muted-foreground max-sm:hidden">{a.hint}</span>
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
 * Today, in order of what matters: how the pay period is going (the ring), what to do about it,
 * the four corners of life in one strip, the rest at a glance, what's coming, and shortcuts. Everything deeper lives in its tab.
 */
function MoneyDashboard({ together, partner }: { together: boolean; partner: string | null }) {
  return (
    <div className="flex min-h-[100dvh] w-full flex-col overflow-x-clip text-foreground">
      <Header />
      <PageMain className="page stack flex-1">
        <TodayGreeting together={together} partner={partner} />
        <PlannerSummary together={together} />
        <LifeBalance />
        <InsightsNudge />
        <TodayGlance />
        <div className="grid w-full items-start gap-4 md:gap-6 lg:grid-cols-2">
            <CatchUpNudge />
            <ComingUpCard />
            <CheckInCard dueOnly />
            <CoupleGoalsCard />
        </div>
        <Shortcuts />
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
  return <MoneyDashboard together={!!couple?.in_couple} partner={couple?.partner_name ?? null} />;
}
