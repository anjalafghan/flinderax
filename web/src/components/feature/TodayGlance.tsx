import type { ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";

import { Chip, Eyebrow, Panel, PillLink, SectionHead, type Accent } from "@/components/ui/panel";
import { useHeroPhoto } from "@/components/feature/today/useHeroPhoto";
import { useJoySummary, useSummary } from "@/hooks/usePlanner";
import type { LifeBalanceData } from "@/hooks/useLifeBalance";
import { freeLabel, getLifeline, lifelineKey } from "@/services/lifeline";
import type { DashboardSummary, Status } from "@/services/types";
import { formatDay } from "@/utils/dates";
import { formatCompactINR, formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { greeting } from "@/utils/today";
import { cn } from "@/utils/cn";

/** One calm line under the greeting. It says how things stand, never scolds. */
const STATUS_LINE: Record<Status, string> = {
  green: "Money is on a comfortable pace this pay period.",
  yellow: "Money is a little snug this pay period. The list below says what helps most.",
  red: "This pay period needs some care. Start with the first thing below.",
};

/** What the brief's label says: the one thing to do, or that there is nothing. */
function doThis(actions: DashboardSummary["actions"]): string {
  if (actions.length === 0) return "Do this · Nothing to move. You're sorted.";
  return `Do this · ${actions.length} ${actions.length === 1 ? "thing" : "things"} below`;
}

/**
 * The morning brief, beside the forecast: what to do, a greeting, how the pay period is going, and
 * three figures (net worth, rhythms, cards due). On a phone the figures shorten (₹1.84L).
 */
export function MorningBrief({
  together,
  balance: b,
  className,
}: {
  together: boolean;
  balance: LifeBalanceData;
  className?: string;
}) {
  const { data } = useSummary();
  if (!data || isBlankSummary(data)) return null;
  const stats: { label: string; dot: Accent; value: string; short: string }[] = [
    ...(b.latest
      ? [{ label: "Net worth", dot: "red" as const, value: formatWholeINR(b.latest.net_worth_paise), short: formatCompactINR(b.latest.net_worth_paise) }]
      : []),
    ...(b.list.length ? [{ label: "Rhythms", dot: "blue" as const, value: `${b.ok} of ${b.list.length}`, short: `${b.ok} / ${b.list.length}` }] : []),
    ...(b.due > 0 ? [{ label: "Cards due", dot: "emerald" as const, value: formatWholeINR(b.due), short: formatCompactINR(b.due) }] : []),
  ];
  return (
    <Panel aria-labelledby="brief-h" className={cn("flex flex-col justify-between gap-3 md:gap-4", className)}>
      <div className="flex flex-col gap-1">
        <Eyebrow className="text-foreground">{doThis(data.actions)}</Eyebrow>
        <h2 id="brief-h" className="m-0 text-balance text-section-title text-foreground">
          {greeting(new Date(), together)}
        </h2>
        <p className="m-0 text-body-sm text-muted-foreground">{STATUS_LINE[data.status]}</p>
      </div>
      {stats.length > 0 && (
        <dl className="m-0 grid grid-cols-3 gap-2 border-t border-separator pt-3 md:gap-3 md:pt-2">
          {stats.map((s) => (
            <div key={s.label}>
              <dt>
                <Eyebrow dot={s.dot} className="tracking-normal">
                  {s.label}
                </Eyebrow>
              </dt>
              <dd className="m-0 mt-0.5 font-mono text-metric-md tabular-nums text-foreground">
                <span className="md:hidden">{s.short}</span>
                <span className="max-md:hidden">{s.value}</span>
              </dd>
            </div>
          ))}
        </dl>
      )}
    </Panel>
  );
}

/** "today", "tomorrow", "in 5 days". */
function inDays(iso: string, today: string): string {
  const d = daysBetween(today, iso);
  if (d <= 0) return "today";
  if (d === 1) return "tomorrow";
  return `in ${d} days`;
}

/** An "At a glance" card: a chip, a title, a big figure, a line, and its way in at the foot. */
function GlanceCard({
  chip,
  title,
  figure,
  line,
  foot,
  media,
}: {
  chip: ReactNode;
  title: string;
  figure?: string;
  line?: string;
  foot: ReactNode;
  media?: ReactNode;
}) {
  return (
    <li className="flex h-full flex-col justify-between overflow-hidden rounded-card border border-separator bg-card">
      {media}
      <div className="flex flex-1 flex-col justify-between gap-3 p-4 md:gap-4 md:p-5">
        <div className="flex flex-col gap-2">
          {!media && <span className="self-start">{chip}</span>}
          <h3 className="m-0 text-card-title text-foreground">{title}</h3>
          {figure && <p className="m-0 font-metric text-metric-xl tabular-nums text-foreground">{figure}</p>}
          {line && <p className="m-0 text-body-sm text-muted-foreground">{line}</p>}
        </div>
        {foot}
      </div>
    </li>
  );
}

/**
 * At a glance and coming up: the Dates money this month (over your latest kept-date photo), the next
 * bill, and where life is heading. Each card only appears once there is something true to say in it.
 */
export function TodayGlance({ together = false }: { together?: boolean }) {
  const { data: summary } = useSummary();
  const { data: joy } = useJoySummary();
  const { data: life } = useQuery({ queryKey: lifelineKey, queryFn: getLifeline });
  const photo = useHeroPhoto(together);

  // Before the money plan is set up there is nothing honest to say about money: the setup steps
  // say what to do, and only the life plan, which needs none of it, is offered here.
  const blank = !!summary && isBlankSummary(summary);
  const cards: ReactNode[] = [];
  const today = localIsoDate();

  if (!blank && joy?.connected && joy.month) {
    const m = joy.month;
    const left = m.budget_paise !== null ? m.budget_paise - m.spent_paise : null;
    const chip = <Chip shade={4}>{left === null ? "The jar is ready" : `${formatWholeINR(Math.max(0, left))} left`}</Chip>;
    cards.push(
      <GlanceCard
        key="dates"
        chip={chip}
        media={
          photo ? (
            <div className="relative h-28 w-full md:h-32">
              <img src={photo.url} alt="" className="photo-mono h-full w-full object-cover" />
              <div className="absolute inset-0 bg-gradient-to-t from-card via-card/30 to-transparent" />
              <span className="absolute left-3 top-3">{chip}</span>
            </div>
          ) : undefined
        }
        title={m.spent_paise > 0 ? "Dates this month" : "The jar is ready"}
        line={
          m.budget_paise !== null
            ? `${formatWholeINR(m.spent_paise)} of ${formatWholeINR(m.budget_paise)} spent. Draw a slip for this week.`
            : "Draw a slip for this week."
        }
        foot={
          <PillLink to="/joy" className="self-start">
            Draw a slip
          </PillLink>
        }
      />,
    );
  }

  const next = blank ? undefined : summary?.upcoming.find((u) => u.kind !== "planned_date");
  if (next) {
    const when = inDays(next.date, today);
    cards.push(
      <GlanceCard
        key="due"
        chip={<Chip shade={2}>Coming up · Due {when}</Chip>}
        title={`${next.label}, ${when}`}
        figure={formatWholeINR(next.amount_paise)}
        line={`${formatWholeINR(next.amount_paise)}, already in the plan before payday.`}
        foot={
          <PillLink to="/plan#afford" className="self-start">
            Can we afford it?
          </PillLink>
        }
      />,
    );
  }

  cards.push(
    <GlanceCard
      key="life"
      chip={<Chip>Life at a glance</Chip>}
      title={life?.saved_profile ? "Work becomes optional" : "Life at a glance"}
      figure={life?.saved_profile ? freeLabel(life.line.marks) : undefined}
      line={
        life?.saved_profile
          ? "Long-horizon projection from your savings and monthly investing pace."
          : "The road ahead, from the wedding on."
      }
      foot={
        <Link to="/glance" viewTransition className="self-start font-mono text-label-sm text-muted-foreground no-underline hover:text-foreground">
          {life?.saved_profile ? `Updated ${formatDay(today)}` : "Open the road ahead"}
        </Link>
      }
    />,
  );

  return (
    <section aria-labelledby="glance-h" className="flex flex-col gap-3 md:gap-4">
      <SectionHead id="glance-h" title="At a glance & coming up" />
      <ul className="m-0 grid list-none items-stretch gap-3 p-0 md:grid-cols-3 md:gap-6">{cards}</ul>
    </section>
  );
}
