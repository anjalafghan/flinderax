import type { ReactNode } from "react";
import { ArrowRight, CalendarCheck, CalendarDays, CalendarRange, type LucideIcon } from "lucide-react";
import { Link, useLocation } from "react-router-dom";

import { Ring } from "@/components/ui/ring";
import { Art } from "@/components/feature/bento-parts";
import { useCheckinStatus } from "@/services/checkin";
import { useDiet } from "@/services/diet";
import { useRewardFund } from "@/services/rewards";
import { cn } from "@/utils/cn";
import { formatDay } from "@/utils/dates";

const CARD = "";

/** One review: a bordered card with its icon, how it stands, a line, and the way in. */
function BentoCard({
  className,
  Icon,
  name,
  description,
  href,
  cta,
  background,
}: {
  className?: string;
  Icon: (p: { className?: string }) => ReactNode;
  name: string;
  description: string;
  href: string;
  cta: string;
  background: ReactNode;
}) {
  return (
    <Link
      to={href}
      viewTransition
      className={cn(
        "relative flex flex-col justify-between gap-3 overflow-hidden rounded-card border border-separator bg-card p-5 text-foreground no-underline transition-colors duration-180 ease-state hover:border-foreground",
        className,
      )}
    >
      {background}
      <Icon className="h-10 w-10" />
      <span className="flex flex-col gap-1">
        <h3 className="m-0 text-card-title">{name}</h3>
        <span className="text-body-sm text-muted-foreground">{description}</span>
        <span className="mt-1 inline-flex items-center gap-1 text-label-sm">
          {cta}
          <ArrowRight className="h-3.5 w-3.5" aria-hidden />
        </span>
      </span>
    </Link>
  );
}

/** A review's mark: its icon in a round, raised, hairline tile. Colour stays in the data. */
function Mark({ icon: Icon, className }: { icon: LucideIcon; className?: string }) {
  return (
    <span aria-hidden className={cn(className, "grid place-items-center rounded-pill border border-separator bg-raised text-foreground")}>
      <Icon className="h-5 w-5" strokeWidth={1.9} />
    </span>
  );
}
const WeekIcon = (p: { className?: string }) => <Mark icon={CalendarDays} {...p} />;
const MonthIcon = (p: { className?: string }) => <Mark icon={CalendarRange} {...p} />;
const QuarterIcon = (p: { className?: string }) => <Mark icon={CalendarCheck} {...p} />;

/**
 * The three reviews as a grid of cards: this week, this month and the quarterly check-in, each
 * with how it stands now. The one you are on is outlined.
 */
export function ReviewBento() {
  const { pathname } = useLocation();
  const { data: diet } = useDiet();
  const { data: fund } = useRewardFund();
  const { data: checkin } = useCheckinStatus();

  const active = (diet?.habits ?? []).filter((h) => h.active && h.target_days > 0);
  const target = active.reduce((a, h) => a + h.target_days, 0);
  const hit = active.reduce(
    (a, h) => a + Math.min(h.target_days, diet?.week.entries.find((e) => e.habit_id === h.id)?.days_hit ?? 0),
    0,
  );
  const weekPct = target > 0 ? Math.round((hit / target) * 100) : null;
  const month = fund?.this_month;
  const score = month?.score ? Math.round(month.score.score_bps / 100) : null;
  const here = (to: string) => (pathname === to ? "ring-2 ring-tint/60" : undefined);

  return (
    <nav aria-label="Reviews">
      <div className="grid auto-rows-[12rem] grid-cols-2 gap-3 lg:grid-cols-4 lg:gap-4">
        <BentoCard
          className={cn(CARD, "col-span-2", here("/review"))}
          Icon={MonthIcon}
          name={score === null ? "This month" : `${score}% this month`}
          description={
            month
              ? `Reward score so far, ${month.days_left} days to go`
              : "How the month is going across money, health, people and the future"
          }
          href="/review"
          cta="Month review"
          background={
            score === null ? null : (
              <Art>
                <Ring value={score} size={56} color="hsl(var(--wheat))" label={`Reward score ${score}%`} />
              </Art>
            )
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1", here("/week"))}
          Icon={WeekIcon}
          name={weekPct === null ? "This week" : `${weekPct}%`}
          description={weekPct === null ? "Habits, people, work and money" : "Of this week's food goals"}
          href="/week"
          cta="This week"
          background={
            weekPct === null ? null : (
              <Art>
                <Ring value={weekPct} size={44} color="hsl(var(--accent-blue))" label={`${weekPct}% of this week's food goals`} />
              </Art>
            )
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1", here("/checkin"), checkin?.status === "overdue" && "[&_h3]:text-warn")}
          Icon={QuarterIcon}
          name={!checkin?.next_due_on ? "Quarter" : checkin.status === "overdue" ? "Due now" : formatDay(checkin.next_due_on)}
          description={
            !checkin?.next_due_on
              ? "The quarterly check-in"
              : checkin.status === "overdue"
                ? "Quarterly check-in, about 20 minutes"
                : "Next quarterly check-in"
          }
          href="/checkin"
          cta="Check-in"
          background={null}
        />
      </div>
    </nav>
  );
}
