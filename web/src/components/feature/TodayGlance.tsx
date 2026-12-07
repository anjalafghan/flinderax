import type { ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import {
  CalendarClock,
  ArrowUpRight,
  Heart,
  Route,
  type LucideIcon,
} from "lucide-react";

import { Ring } from "@/components/ui/ring";
import { useJoySummary, useSummary } from "@/hooks/usePlanner";
import { freeLabel, getLifeline, lifelineKey } from "@/services/lifeline";
import type { Status } from "@/services/types";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { greeting } from "@/utils/today";
import { useLifeBalance } from "@/hooks/useLifeBalance";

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
      <span className="flex h-9 w-9 items-center justify-center rounded-full border border-separator bg-card text-foreground ring-2 ring-canvas">
        <Heart className="h-4 w-4 fill-current" aria-hidden />
      </span>
      <span className="-ml-2 flex h-9 w-9 items-center justify-center rounded-full bg-blush text-[14px] font-semibold text-on-blush ring-2 ring-canvas">
        {partner.trim().charAt(0).toUpperCase() || "?"}
      </span>
    </Link>
  );
}

/** Today's brief: the date, a greeting, how the pay period is going, three figures, and the two of you. */
export function TodayGreeting({ together, partner }: { together: boolean; partner?: string | null }) {
  const { data } = useSummary();
  const b = useLifeBalance();
  const now = new Date();
  const ready = !!data && !isBlankSummary(data);
  const stats: { label: string; dot: string; value: string }[] = ready
    ? [
        ...(b.latest ? [{ label: "Net worth", dot: "bg-accent-red", value: formatWholeINR(b.latest.net_worth_paise) }] : []),
        ...(b.list.length ? [{ label: "Rhythms", dot: "bg-accent-blue", value: `${b.ok}/${b.list.length}` }] : []),
        ...(b.due > 0 ? [{ label: "Cards due", dot: "bg-foreground", value: formatWholeINR(b.due) }] : []),
      ]
    : [];
  return (
    <header className="flex flex-col gap-5 md:flex-row md:items-end md:justify-between">
      <div className="flex min-w-0 items-end gap-4">
        <div className="min-w-0">
          <p className="eyebrow m-0 flex items-center gap-2">
            <span aria-hidden className="h-1.5 w-1.5 rounded-full bg-accent-amber" />
            {now.toLocaleDateString("en-IN", { weekday: "long", day: "numeric", month: "long" })}
          </p>
          <h1 className="large-title m-0 mt-2">{greeting(now, together)}</h1>
          {ready && <p className="page-sub">{STATUS_LINE[data.status]}</p>}
        </div>
        {together && partner && (
          <span className="md:hidden">
            <Pair partner={partner} />
          </span>
        )}
      </div>
      <div className="flex items-center gap-4">
        {stats.length > 0 && (
          <dl className="m-0 flex flex-wrap gap-x-6 gap-y-3">
            {stats.map((s) => (
              <div key={s.label} className="flex flex-col gap-1">
                <dt className="eyebrow flex items-center gap-1.5">
                  <span aria-hidden className={`h-1.5 w-1.5 rounded-full ${s.dot}`} />
                  {s.label}
                </dt>
                <dd className="m-0 font-mono text-[15px] font-semibold tabular-nums">{s.value}</dd>
              </div>
            ))}
          </dl>
        )}
        {together && partner && (
          <span className="max-md:hidden">
            <Pair partner={partner} />
          </span>
        )}
      </div>
    </header>
  );
}

/**
 * One glance card: a bordered icon tile, what it is, the detail under it, an optional drawing, and an
 * arrow. The whole card is the link.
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
    <li className="min-w-0">
      <Link
        to={to}
        viewTransition
        className="group flex h-full min-h-[8.5rem] flex-col gap-3 rounded-2xl border border-separator bg-card p-5 text-foreground no-underline transition-colors hover:border-foreground/40"
      >
        <span className="flex items-start justify-between gap-3">
          <span
            aria-hidden
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-separator bg-raised"
          >
            <Icon className="h-[18px] w-[18px]" strokeWidth={1.8} style={{ color }} />
          </span>
          {trailing ?? (
            <ArrowUpRight className="h-4 w-4 shrink-0 text-muted-foreground transition-transform group-hover:-translate-y-0.5 group-hover:translate-x-0.5" aria-hidden />
          )}
        </span>
        <span className="mt-auto flex min-w-0 flex-col gap-1">
          <span className="font-display text-[16px] font-semibold leading-[22px]">{title}</span>
          <span className="text-[13px] leading-[18px] text-muted-foreground">{detail}</span>
        </span>
      </Link>
    </li>
  );
}

/** "today", "tomorrow", "in 5 days". */
function inDays(iso: string, today: string): string {
  const d = daysBetween(today, iso);
  if (d <= 0) return "today";
  if (d === 1) return "tomorrow";
  return `in ${d} days`;
}

/**
 * Today at a glance: the next bill, the date jar and where life is heading. Net worth, habits and
 * cards live in the life-balance bento above. Each row only appears once there is something true to say in it.
 */
export function TodayGlance() {
  const { data: summary } = useSummary();
  const { data: joy } = useJoySummary();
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
        color="hsl(var(--accent-red))"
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
        color="hsl(var(--blush))"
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
              color="hsl(var(--blush))"
              track="hsl(var(--raised))"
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
      color="hsl(var(--accent-emerald))"
      title="Life at a glance"
      detail={
        life?.saved_profile
          ? `Work becomes optional: ${freeLabel(life.line.marks).toLowerCase()}`
          : "The road ahead, from the wedding on"
      }
    />,
  );

  if (rows.length === 0) return null;
  return (
    <section aria-labelledby="glance-h">
      <h2 id="glance-h" className="section-head">
        At a glance
      </h2>
      <ul className="m-0 grid list-none gap-3 p-0 sm:grid-cols-2 md:gap-4 xl:grid-cols-3">{rows}</ul>
    </section>
  );
}
