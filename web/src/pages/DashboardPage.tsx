import { useQuery } from "@tanstack/react-query";
import { ChevronRight, CircleHelp, Heart, ListFilter, Plus, type LucideIcon } from "lucide-react";
import { Link } from "react-router-dom";

import { Header } from "@/components/layout/Header";
import { BlurFade } from "@/components/magicui/blur-fade";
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

/** The things people come to Today to do, as one group of rows. */
const SHORTCUTS: { to: string; label: string; hint: string; icon: LucideIcon; color: string }[] = [
  { to: "/spending", label: "Log spending", hint: "Paste a bank text, upload or add by hand", icon: Plus, color: "hsl(var(--tint))" },
  { to: "/plan#afford", label: "Can we afford it?", hint: "Check before you buy", icon: CircleHelp, color: "hsl(var(--sys-blue))" },
  { to: "/spending/sort", label: "Sort new payees", hint: "Give each one a category once", icon: ListFilter, color: "hsl(var(--sys-orange))" },
  { to: "/joy", label: "Plan a date", hint: "Draw a slip for this week", icon: Heart, color: "hsl(var(--sys-pink))" },
];

function Shortcuts() {
  return (
    <section aria-labelledby="shortcuts-h">
      <h2 id="shortcuts-h" className="section-head">
        Shortcuts
      </h2>
      <nav aria-label="Quick actions">
        <ul className="glass m-0 grid list-none overflow-hidden rounded-2xl p-0 md:grid-cols-2">
          {SHORTCUTS.map((a) => (
            <li key={a.label} className="group/row">
              <Link
                to={a.to}
                viewTransition
                className="flex min-h-[60px] items-center gap-3.5 pl-4 text-foreground no-underline hover:bg-fill/40 active:bg-fill"
              >
                <span
                  aria-hidden
                  className="flex h-[30px] w-[30px] shrink-0 items-center justify-center rounded-[8px] text-white"
                  style={{ background: a.color }}
                >
                  <a.icon className="h-[18px] w-[18px]" strokeWidth={2} />
                </span>
                <span className="flex min-w-0 flex-1 items-center gap-3 py-2.5 pr-3 shadow-[inset_0_-0.5px_0_hsl(var(--separator))] group-last/row:shadow-none md:[.group\/row:nth-last-child(2)_&]:shadow-none">
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="text-[17px] leading-[22px] md:text-[15px] md:leading-5">{a.label}</span>
                    <span className="truncate text-[15px] leading-5 text-muted-foreground md:text-[13px] md:leading-[18px]">
                      {a.hint}
                    </span>
                  </span>
                  <ChevronRight className="h-4 w-4 shrink-0 text-muted-foreground/60" strokeWidth={2.4} aria-hidden />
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
      <main className="page stack flex-1">
        <TodayGreeting together={together} partner={partner} />
        <BlurFade duration={0.5} offset={8}>
          <PlannerSummary />
        </BlurFade>
        <LifeBalance />
        <InsightsNudge />
        <div className="grid w-full items-start gap-8 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)] lg:gap-6">
          <TodayGlance />
          <div className="flex flex-col gap-4">
            <CatchUpNudge />
            <ComingUpCard />
            <CheckInCard dueOnly />
            <CoupleGoalsCard />
          </div>
        </div>
        <Shortcuts />
      </main>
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
