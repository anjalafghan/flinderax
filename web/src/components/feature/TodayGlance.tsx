import type { ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import {
  CalendarClock,
  ChevronRight,
  CreditCard,
  Heart,
  Route,
  type LucideIcon,
} from "lucide-react";

import { Ring } from "@/components/ui/ring";
import { useCards, formatCardPaise } from "@/hooks/useCards";
import { useJoySummary, useSummary } from "@/hooks/usePlanner";
import { freeLabel, getLifeline, lifelineKey } from "@/services/lifeline";
import type { Status } from "@/services/types";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { greeting } from "@/utils/today";

/** One calm line under the greeting. It says how things stand, never scolds. */
const STATUS_LINE: Record<Status, string> = {
  green: "Money is on a comfortable pace this pay period.",
  yellow: "Money is a little snug this pay period. The list below says what helps most.",
  red: "This pay period needs some care. Start with the first thing below.",
};

/** Whose home this is: the partner's initial beside a heart, linking to the two of you in Dates. */
function Pair({ partner }: { partner: string }) {
  return (
    <Link
      to="/joy"
      viewTransition
      aria-label={`You and ${partner}: open Dates`}
      className="flex shrink-0 items-center no-underline"
    >
      <span className="flex h-9 w-9 items-center justify-center rounded-full bg-tint text-primary-foreground ring-2 ring-canvas">
        <Heart className="h-4 w-4 fill-current" aria-hidden />
      </span>
      <span className="-ml-2 flex h-9 w-9 items-center justify-center rounded-full bg-[hsl(var(--sys-pink))] text-[15px] font-semibold text-white ring-2 ring-canvas">
        {partner.trim().charAt(0).toUpperCase() || "?"}
      </span>
    </Link>
  );
}

/** Today's large title: the date, a greeting, how the pay period is going, and the two of you. */
export function TodayGreeting({ together, partner }: { together: boolean; partner?: string | null }) {
  const { data } = useSummary();
  const now = new Date();
  return (
    <header className="flex items-end justify-between gap-4">
      <div className="min-w-0">
        <p className="m-0 text-[15px] font-medium text-muted-foreground">
          {now.toLocaleDateString("en-IN", { weekday: "long", day: "numeric", month: "long" })}
        </p>
        <h1 className="large-title m-0">{greeting(now, together)}</h1>
        {data && !isBlankSummary(data) && <p className="page-sub">{STATUS_LINE[data.status]}</p>}
      </div>
      {together && partner && <Pair partner={partner} />}
    </header>
  );
}

/**
 * One row of the glance group, as in Settings: a coloured icon, what it is, the detail under it,
 * an optional drawing on the right, and a chevron. The whole row is the link.
 */
function GlanceRow({
  to,
  icon: Icon,
  color,
  title,
  detail,
  trailing,
}: {
  to: string;
  icon: LucideIcon;
  color: string;
  title: string;
  detail: ReactNode;
  trailing?: ReactNode;
}) {
  return (
    <li className="group/row">
      <Link
        to={to}
        viewTransition
        className="flex min-h-[60px] items-center gap-3.5 pl-4 text-foreground no-underline hover:bg-fill/40 active:bg-fill"
      >
        <span
          aria-hidden
          className="flex h-[30px] w-[30px] shrink-0 items-center justify-center rounded-[8px] text-white"
          style={{ background: color }}
        >
          <Icon className="h-[18px] w-[18px]" strokeWidth={2} />
        </span>
        <span className="flex min-w-0 flex-1 items-center gap-3 py-2.5 pr-3 shadow-[inset_0_-0.5px_0_hsl(var(--separator))] group-last/row:shadow-none">
          <span className="flex min-w-0 flex-1 flex-col">
            <span className="text-[17px] leading-[22px] md:text-[15px] md:leading-5">{title}</span>
            <span className="truncate text-[15px] leading-5 text-muted-foreground md:text-[13px] md:leading-[18px]">
              {detail}
            </span>
          </span>
          {trailing}
          <ChevronRight className="h-4 w-4 shrink-0 text-muted-foreground/60" strokeWidth={2.4} aria-hidden />
        </span>
      </Link>
    </li>
  );
}

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** "today", "tomorrow", "in 5 days". */
function inDays(iso: string, today: string): string {
  const d = daysBetween(today, iso);
  if (d <= 0) return "today";
  if (d === 1) return "tomorrow";
  return `in ${d} days`;
}

/**
 * Today at a glance: the next bill, the date jar, where life is heading and the cards. Net worth and
 * habits live in the life-balance strip above. Each row only appears once there is something true to say in it.
 */
export function TodayGlance() {
  const { data: summary } = useSummary();
  const { data: joy } = useJoySummary();
  const { data: cards } = useCards();
  const { data: life } = useQuery({ queryKey: lifelineKey, queryFn: getLifeline });

  // Before the money plan is set up there is nothing honest to say about money: the setup steps
  // say what to do, and only the life plan, which needs none of it, is offered here.
  const blank = !!summary && isBlankSummary(summary);
  const rows: ReactNode[] = [];
  const today = localIsoDate();

  const next = blank ? undefined : summary?.upcoming.find((u) => u.kind !== "planned_date");
  if (next) {
    rows.push(
      <GlanceRow
        key="due"
        to="/plan"
        icon={CalendarClock}
        color="hsl(var(--sys-orange))"
        title={`${next.label}, ${inDays(next.date, today)}`}
        detail={`${formatWholeINR(next.amount_paise)}, already in the plan`}
      />,
    );
  }

  if (!blank && joy?.connected && joy.month) {
    const m = joy.month;
    rows.push(
      <GlanceRow
        key="dates"
        to="/joy"
        icon={Heart}
        color="hsl(var(--sys-pink))"
        title={m.spent_paise > 0 ? "Dates this month" : "The jar is ready"}
        detail={
          m.budget_paise !== null
            ? `${formatWholeINR(m.spent_paise)} of ${formatWholeINR(m.budget_paise)} spent. Draw a slip`
            : "Draw a slip for this week"
        }
        trailing={
          m.budget_paise ? (
            <Ring
              value={(m.spent_paise / m.budget_paise) * 100}
              size={34}
              thickness={14}
              color="hsl(var(--sys-pink))"
              label="Date budget used"
            />
          ) : undefined
        }
      />,
    );
  }

  rows.push(
    <GlanceRow
      key="life"
      to="/glance"
      icon={Route}
      color="hsl(var(--sys-purple))"
      title="Life at a glance"
      detail={
        life?.saved_profile
          ? `Work becomes optional: ${freeLabel(life.line.marks).toLowerCase()}`
          : "The road ahead, from the wedding on"
      }
    />,
  );

  if (!blank && cards && cards.length > 0) {
    const due = cards.reduce((acc, c) => acc + c.last_total_due_paise, 0);
    rows.push(
      <GlanceRow
        key="cards"
        to="/cards"
        icon={CreditCard}
        color="hsl(var(--sys-indigo))"
        title="Cards"
        detail={due > 0 ? `${formatCardPaise(due)} due across ${plural(cards.length, "card", "cards")}` : "Nothing due"}
      />,
    );
  }

  if (rows.length === 0) return null;
  return (
    <section aria-labelledby="glance-h">
      <h2 id="glance-h" className="section-head">
        At a glance
      </h2>
      <ul className="glass m-0 list-none overflow-hidden rounded-2xl p-0">{rows}</ul>
    </section>
  );
}
