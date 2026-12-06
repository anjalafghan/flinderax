import { useQuery } from "@tanstack/react-query";
import { ArrowRight, Zap } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Link } from "react-router-dom";

import { Header } from "@/components/layout/Header";
import { MagicCard } from "@/components/ui/magic-card";
import { ScrollProgress } from "@/components/ui/scroll-progress";
import { LockedIcon, SpendIcon } from "@/components/feature/bento-parts";
import { cn } from "@/utils/cn";
import { Skeleton } from "@/components/ui/skeleton";
import { CategoryBars } from "@/components/feature/CategoryBars";
import { Bars, Legend, type BarSeries } from "@/components/feature/glance/Bars";
import { RoadAhead } from "@/components/feature/glance/RoadAhead";
import { Figure, Mark, Meter, Tag } from "@/components/feature/glance/parts";
import { hue, type Hue } from "@/components/feature/life/hue";
import {
  chartMonths,
  datesStats,
  dayShort,
  getaways,
  jarBudget,
  monthShort,
  outflowMonths,
  pct,
} from "@/components/feature/glance/glance";
import { categoryLabel } from "@/utils/spending";
import { useGoals, useSummary } from "@/hooks/usePlanner";
import { getCouple, keys as joyKeys } from "@/joy/api";
import { getKept, keptKey } from "@/joy/kept/api";
import { useAnalytics } from "@/services/analytics";
import { useRewardFund } from "@/services/rewards";
import { useRoad } from "@/services/road";
import { useYear } from "@/services/year";
import type { DashboardSummary } from "@/services/types";
import { formatWholeINR } from "@/utils/money";
import { PageMain } from "@/components/layout/PageMain";

/** Whole rupees: this page is about the shape of things, not the paise. */
const rupees = formatWholeINR;

// Spending coral, investing mint, what is promised sky: the same colours as the rest of the app.
const MONEY_SERIES: BarSeries[] = [
  { name: "Spent", color: hue("coral") },
  { name: "Invested", color: hue("mint") },
];
const OUTFLOW_SERIES: BarSeries[] = [{ name: "Promised", color: hue("sky") }];

/** Reward areas in order: money, health, relationships, the future. */
const AREA_HUES: Hue[] = ["mint", "coral", "rose", "sky"];

/** "Where spending went" names this many; the rest share one line. */
const TOP_CATEGORIES = 5;

const SECTIONS = [
  ["now", "Now"],
  ["so-far", "Money so far"],
  ["ahead", "Ahead"],
  ["us", "Us"],
  ["road", "The road"],
] as const;
/** One array for the page's life, so the scroll watcher is set up once. */
const SECTION_IDS = SECTIONS.map(([id]) => id);

/** The section nearest the top of the screen, so its chip can light up while you scroll. */
function useActiveSection(ids: readonly string[]): string {
  const [active, setActive] = useState(ids[0]);
  useEffect(() => {
    if (typeof IntersectionObserver === "undefined") return;
    const seen = new Map<string, boolean>();
    // The last section is often too short to reach the band: at the very bottom, it is the current one.
    const atEnd = () =>
      window.innerHeight + window.scrollY >=
      document.documentElement.scrollHeight - 4;
    const pick = () => {
      const first = atEnd()
        ? ids[ids.length - 1]
        : ids.find((id) => seen.get(id));
      if (first) setActive(first);
    };
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) seen.set(e.target.id, e.isIntersecting);
        pick();
      },
      // A band across the upper part of the screen: a section is "current" while it crosses it.
      { rootMargin: "-20% 0px -65% 0px" },
    );
    for (const id of ids) {
      const el = document.getElementById(id);
      if (el) io.observe(el);
    }
    const onScroll = () => {
      if (atEnd()) pick();
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      io.disconnect();
      window.removeEventListener("scroll", onScroll);
    };
  }, [ids]);
  return active;
}

function Section({
  id,
  title,
  aside,
  children,
}: {
  id: string;
  title: string;
  aside?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section
      id={id}
      aria-labelledby={`${id}-k`}
      className="flex scroll-mt-24 flex-col gap-3"
    >
      <div className="flex items-baseline justify-between gap-3">
        <h2 id={`${id}-k`} className="title-2 m-0">
          {title}
        </h2>
        {aside}
      </div>
      {children}
    </section>
  );
}

function Panel({
  title,
  sub,
  aside,
  children,
  to,
  className,
}: {
  title: string;
  sub?: ReactNode;
  aside?: ReactNode;
  children: ReactNode;
  to?: string;
  className?: string;
}) {
  return (
    <div className={cn("glass flex min-w-0 flex-col gap-4 rounded-2xl p-5", className)}>
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h3 className="headline m-0">{title}</h3>
          {sub && <p className="footnote mt-0.5">{sub}</p>}
        </div>
        <div className="flex shrink-0 items-center gap-3">
          {aside}
          {to && (
            <Link
              to={to}
              viewTransition
              className="-m-3 grid h-11 w-11 shrink-0 place-items-center rounded-full text-brand-ink transition-colors hover:bg-brand-tint"
              aria-label={`Open ${title}`}
            >
              <ArrowRight className="h-4 w-4" strokeWidth={1.5} />
            </Link>
          )}
        </div>
      </div>
      {children}
    </div>
  );
}

function Loading({ h = 160 }: { h?: number }) {
  return (
    <div style={{ height: h }} aria-busy="true">
      <Skeleton className="h-full w-full rounded-xl" />
    </div>
  );
}

function Failed() {
  return (
    <p className="text-sm text-muted-foreground">
      This part didn't load. Pull to refresh, or try again in a moment.
    </p>
  );
}

/** The sentence under the title, with its two figures marked: where spending stands, how the dates went. */
function Lede({
  s,
  dates,
}: {
  s: DashboardSummary;
  dates: { kept: number; average: number | null } | null;
}) {
  const sp = s.spending;
  const days = `${s.days_left} day${s.days_left === 1 ? "" : "s"} to go`;
  const money = !sp.tracked ? (
    <>Spending isn't tracked yet</>
  ) : sp.overspend_paise > 0 ? (
    <>
      Spending is <Mark>{rupees(sp.overspend_paise)}</Mark> past its{" "}
      {rupees(sp.allowance_paise)} allowance with {days}
    </>
  ) : (
    <>
      Spending is <Mark>{rupees(sp.left_paise)}</Mark> inside its{" "}
      {rupees(sp.allowance_paise)} allowance with {days}
    </>
  );
  if (!dates || dates.kept === 0) return <>{money}.</>;
  return (
    <>
      {money}, and{" "}
      <Mark>
        {dates.kept} date{dates.kept === 1 ? "" : "s"}
      </Mark>{" "}
      kept from the jar
      {dates.average !== null && <>, rated {dates.average} out of 5 on average</>}.
    </>
  );
}

/** One of the three small figures under the balances: a label, a corner note, the figure, a line. */
function Metric({
  label,
  corner,
  cornerTone,
  children,
  foot,
  to,
}: {
  label: string;
  corner?: string;
  cornerTone?: string;
  children: ReactNode;
  foot: ReactNode;
  to: string;
}) {
  return (
    <Link
      to={to}
      viewTransition
      className="glass flex min-w-0 flex-col justify-between gap-3 rounded-2xl p-4 text-foreground no-underline transition-colors hover:bg-card/80"
    >
      <span className="flex items-baseline justify-between gap-2 text-[13px] font-semibold text-muted-foreground">
        {label}
        {corner && (
          <span className="tabular-nums" style={{ color: cornerTone }}>
            {corner}
          </span>
        )}
      </span>
      <span className="flex flex-col gap-1.5">
        {children}
        <span className="footnote tabular-nums">{foot}</span>
      </span>
    </Link>
  );
}

function Balance({
  label,
  paise,
  foot,
  icon,
}: {
  label: string;
  paise: number;
  foot: string;
  icon: ReactNode;
}) {
  return (
    <MagicCard
      className="rounded-2xl"
      gradientColor="hsl(var(--tint) / 0.08)"
      gradientFrom="hsl(var(--tint))"
      gradientTo="hsl(var(--wheat))"
    >
      <Link
        to="/accounts"
        viewTransition
        className="flex items-center justify-between gap-4 p-5 text-foreground no-underline"
      >
        <span className="flex min-w-0 flex-col gap-1">
          <span className="footnote truncate">{label}</span>
          <Figure paise={paise} format={rupees} className="text-[28px] leading-8" />
          <span className="footnote">{foot}</span>
        </span>
        {icon}
      </Link>
    </MagicCard>
  );
}

export default function GlancePage() {
  const summary = useSummary();
  const analytics = useAnalytics();
  const year = useYear();
  const goals = useGoals();
  const fund = useRewardFund();
  const road = useRoad();
  const couple = useQuery({
    queryKey: joyKeys.couple,
    queryFn: getCouple,
    retry: 1,
  });
  const kept = useQuery({
    queryKey: keptKey,
    queryFn: getKept,
    retry: 1,
    enabled: !!couple.data?.in_couple,
  });
  const active = useActiveSection(SECTION_IDS);

  const s = summary.data;
  const stats = kept.data ? datesStats(kept.data) : null;
  const months = analytics.data ? chartMonths(analytics.data.months) : [];
  const outflows = year.data ? outflowMonths(year.data) : [];
  const median = outflows.length
    ? [...outflows].sort((a, b) => a.total_paise - b.total_paise)[
        Math.floor(outflows.length / 2)
      ].total_paise
    : 0;
  const allCats = (analytics.data?.categories ?? []).map((c) => ({
    category: c.category,
    amount_paise: c.paise,
  }));
  const cats = allCats.slice(0, TOP_CATEGORIES);
  const rest = allCats.slice(TOP_CATEGORIES);
  const restTotal = rest.reduce((t, c) => t + c.amount_paise, 0);
  const catTotal = allCats.reduce((t, c) => t + c.amount_paise, 0);
  const score = fund.data?.this_month.score;
  const jar = kept.data ? jarBudget(kept.data) : null;
  const trips = kept.data ? getaways(kept.data) : [];
  const jarSaved = jar ? Math.max(0, jar.budget_paise - jar.spent_paise) : 0;
  const wedding = road.data?.milestones.find(
    (m) =>
      m.source === "life" && m.area === "family" && /wedding/i.test(m.title),
  );
  const focus = score?.focus
    ? score.areas.find((a) => a.area === score.focus)
    : undefined;
  const spentShare =
    s && s.spending.allowance_paise > 0
      ? (s.spending.spent_paise / s.spending.allowance_paise) * 100
      : 0;
  const over = !!s && s.spending.overspend_paise > 0;

  return (
    <div className="min-h-screen text-foreground">
      <ScrollProgress className="h-0.5 bg-none bg-tint" />
      <Header />
      <PageMain className="page flex flex-col gap-10">
        <div>
          <h1 className="page-title">At a glance</h1>
          {s ? (
            <p className="page-sub max-w-[62ch]" data-testid="glance-lede">
              <Lede s={s} dates={stats} />
            </p>
          ) : (
            <Skeleton className="mt-3 h-5 w-2/3" />
          )}
          <nav aria-label="Sections" className="mt-4 flex flex-wrap gap-2">
            {SECTIONS.map(([id, label]) => (
              <a
                key={id}
                href={`#${id}`}
                aria-current={active === id ? "location" : undefined}
                className={cn(
                  "inline-flex min-h-9 items-center rounded-full px-3.5 text-[15px] font-medium no-underline transition-colors",
                  active === id
                    ? "bg-brand-tint text-brand-ink"
                    : "bg-fill text-foreground hover:bg-fill/70",
                )}
              >
                {label}
              </a>
            ))}
          </nav>
        </div>

        <Section id="now" title="Now">
          {summary.isLoading ? (
            <Loading h={110} />
          ) : !s ? (
            <Failed />
          ) : (
            <>
              <div className="grid gap-3 sm:grid-cols-2">
                <Balance
                  label={`${s.pots.spending.account_name ?? "Spending account"} · Spending pot`}
                  paise={s.pots.spending.balance_paise}
                  foot="Available today"
                  icon={<SpendIcon className="h-10 w-10 shrink-0" />}
                />
                <Balance
                  label={`Locked away · ${s.pots.locked.count} deposit${s.pots.locked.count === 1 ? "" : "s"}`}
                  paise={s.pots.locked.total_paise}
                  foot="Fixed deposits, out of reach"
                  icon={<LockedIcon className="h-10 w-10 shrink-0" />}
                />
              </div>
              <div className="grid gap-3 sm:grid-cols-3">
                <Metric
                  label="Spent this period"
                  corner={
                    s.spending.allowance_paise > 0
                      ? `${Math.round(spentShare)}%`
                      : undefined
                  }
                  cornerTone={over ? "hsl(var(--over))" : "hsl(var(--tint))"}
                  foot={`of ${rupees(s.spending.allowance_paise)} allowance`}
                  to="/spending"
                >
                  <span
                    className={cn("font-rounded text-[24px] leading-7", over && "text-over")}
                  >
                    {rupees(s.spending.spent_paise)}
                  </span>
                  <Meter
                    value={spentShare}
                    color={over ? "hsl(var(--over))" : "hsl(var(--tint))"}
                  />
                </Metric>
                {s.next_period && (
                  <Metric
                    label={s.next_period.label}
                    corner={dayShort(s.next_period.arrives)}
                    foot={`After promises · of ${rupees(s.next_period.income_paise)}`}
                    to="/year"
                  >
                    <span
                      className={cn(
                        "font-rounded text-[24px] leading-7",
                        s.next_period.left_paise < 0 && "text-over",
                      )}
                    >
                      {rupees(s.next_period.left_paise)}
                    </span>
                  </Metric>
                )}
                {score && (
                  <Metric
                    label="Reward score"
                    corner={`${Math.round(score.score_bps / 100)}%`}
                    cornerTone="hsl(var(--wheat))"
                    foot={`Earned ${rupees(score.earned_paise)} · paid ${rupees(score.payout_paise)}`}
                    to="/"
                  >
                    <span className="font-rounded text-[24px] leading-7">
                      {rupees(score.earned_paise)}
                    </span>
                    <Meter value={score.score_bps / 100} color="hsl(var(--wheat))" />
                  </Metric>
                )}
              </div>
            </>
          )}
        </Section>

        <Section id="so-far" title="Money so far">
          <div className="grid items-start gap-4 lg:grid-cols-2">
            <Panel
              title="Spent and invested, month by month"
              sub="Card bills count as transfers, so card purchases show as one bill."
              aside={<Legend series={MONEY_SERIES} />}
              to="/spending"
            >
              {analytics.isLoading ? (
                <Loading h={220} />
              ) : analytics.isError ? (
                <Failed />
              ) : months.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                  Import a statement and the months fill in.
                </p>
              ) : (
                <Bars
                  label="Bar chart of money spent and invested each month"
                  series={MONEY_SERIES}
                  rows={months.map((m) => ({
                    key: m.month,
                    label: monthShort(m.month),
                    values: [m.spend_paise, m.invested_paise],
                  }))}
                />
              )}
            </Panel>
            <Panel
              title="Where spending went"
              sub="Last 90 days, biggest first."
              to="/spending/sort"
            >
              {analytics.isLoading ? (
                <Loading />
              ) : analytics.isError ? (
                <Failed />
              ) : cats.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                  No spending in the last 90 days yet.
                </p>
              ) : (
                <>
                  <CategoryBars rows={cats} total={catTotal} />
                  {rest.length > 0 && (
                    <p className="flex items-baseline justify-between gap-3 border-t border-separator pt-3 text-[13px] text-muted-foreground">
                      <span className="min-w-0 truncate">
                        {rest.map((c) => categoryLabel(c.category)).join(", ")}
                      </span>
                      <span className="shrink-0 tabular-nums">
                        {rupees(restTotal)} ·{" "}
                        {Math.round((restTotal / Math.max(1, catTotal)) * 100)}%
                      </span>
                    </p>
                  )}
                </>
              )}
            </Panel>
          </div>
        </Section>

        <Section id="ahead" title="Ahead">
          <Panel
            title="What's already promised, the next 12 months"
            sub="Every commitment in the month it falls due, plus the year's one-off payments. Heavier months are marked."
            aside={
              <span className="hidden items-center gap-1.5 text-[13px] text-muted-foreground sm:inline-flex">
                <i
                  aria-hidden
                  className="inline-block h-2.5 w-2.5 rounded-full bg-over"
                />
                Heavy month
              </span>
            }
            to="/year"
          >
            {year.isLoading ? (
              <Loading h={220} />
            ) : year.isError ? (
              <Failed />
            ) : (
              <Bars
                label="Bar chart of committed outflows in each of the next twelve months"
                series={OUTFLOW_SERIES}
                rows={outflows.map((o) => ({
                  key: o.month,
                  label: monthShort(o.month),
                  values: [o.total_paise],
                  flag: median > 0 && o.total_paise > median * 1.25,
                  notes: [
                    `Fixed ${rupees(o.fixed_paise)}`,
                    ...(o.lumpy_paise > 0
                      ? [
                          `One-offs ${rupees(o.lumpy_paise)}: ${o.items.join(", ")}`,
                        ]
                      : []),
                  ],
                }))}
              />
            )}
          </Panel>
          <div className="grid items-start gap-4 lg:grid-cols-2">
            <Panel title="Goals" to="/plan">
              {goals.isLoading ? (
                <Loading />
              ) : !goals.data || goals.data.goals.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                  No savings goals yet. Add one in Budget.
                </p>
              ) : (
                <ul className="ledger divide-y divide-separator">
                  {goals.data.goals.map((g) => {
                    const behind = g.status === "behind";
                    return (
                      <li key={g.id} className="flex flex-col gap-1.5 py-3 first:pt-0 last:pb-0">
                        <div className="flex items-center justify-between gap-3">
                          <span className="min-w-0 truncate text-[15px] font-medium">
                            {g.name}
                          </span>
                          <Tag tone={behind ? "over" : g.status === "open" ? "quiet" : "good"}>
                            {behind
                              ? "Behind"
                              : g.status === "done"
                                ? "Done"
                                : g.status === "open"
                                  ? "No date"
                                  : "On track"}
                          </Tag>
                        </div>
                        <Meter
                          value={pct(g.saved_paise, g.target_paise)}
                          color={behind ? "hsl(var(--over))" : "hsl(var(--tint))"}
                        />
                        <span className="footnote tabular-nums">
                          {rupees(g.saved_paise)} of {rupees(g.target_paise)}
                          {g.target_date && (
                            <>
                              {" "}
                              by {dayShort(g.target_date)}{" "}
                              {g.target_date.slice(0, 4)}
                            </>
                          )}
                          {g.needs_monthly_paise > 0 && (
                            <> · needs {rupees(g.needs_monthly_paise)} a month</>
                          )}
                        </span>
                      </li>
                    );
                  })}
                </ul>
              )}
            </Panel>
            <Panel title="Coming up next" to="/money">
              {!s ? (
                <Loading />
              ) : s.upcoming.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                  Nothing due in the next few weeks.
                </p>
              ) : (
                <ul className="ledger">
                  {s.upcoming.map((u) => (
                    <li
                      key={`${u.date}-${u.label}`}
                      className="ledger-row min-h-0 py-2 text-[15px] first:pt-0 last:pb-0"
                    >
                      <span className="flex min-w-0 items-baseline gap-3">
                        <span className="w-14 shrink-0 text-[13px] tabular-nums text-muted-foreground">
                          {dayShort(u.date)}
                        </span>
                        <span className="min-w-0 truncate">{u.label}</span>
                      </span>
                      <span className="shrink-0 tabular-nums">
                        {rupees(u.amount_paise)}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </Panel>
          </div>
        </Section>

        <Section id="us" title="Us">
          <div className="grid items-start gap-4 lg:grid-cols-2">
            {couple.data?.in_couple ? (
              <Panel
                title="The date jar"
                sub={
                  jar && jar.budget_paise > 0
                    ? `${rupees(jar.spent_paise)} of a ${rupees(jar.budget_paise)} dates budget this month.`
                    : undefined
                }
                to="/joy/kept"
              >
                {kept.isLoading ? (
                  <Loading />
                ) : !kept.data ? (
                  <Failed />
                ) : (
                  <>
                    <ul className="ledger">
                      {kept.data.months
                        .flatMap((m) => m.items)
                        .slice(0, 5)
                        .map((d) => (
                          <li
                            key={d.id}
                            className="ledger-row min-h-0 py-2 first:pt-0 last:pb-0"
                          >
                            <span className="flex min-w-0 items-baseline gap-3">
                              <span className="w-14 shrink-0 text-[13px] tabular-nums text-muted-foreground">
                                {dayShort(d.day)}
                              </span>
                              <span className="flex min-w-0 flex-col">
                                <span className="truncate text-[15px]">{d.title}</span>
                                {d.place && (
                                  <span className="footnote truncate">{d.place}</span>
                                )}
                              </span>
                            </span>
                            <span className="flex shrink-0 items-center gap-2">
                              {d.rating ? <Tag tone="tint">{d.rating}★</Tag> : null}
                              <span className="w-16 text-right text-[15px] tabular-nums">
                                {d.cost_actual || "—"}
                              </span>
                            </span>
                          </li>
                        ))}
                    </ul>
                    {stats && (
                      <p className="flex items-baseline justify-between gap-3 border-t border-separator pt-3 text-[13px]">
                        <span className="text-muted-foreground">
                          {stats.kept} kept · {rupees(stats.spent_paise)} spent ·{" "}
                          {kept.data.skipped.length} put back for another day
                        </span>
                        {jarSaved > 0 && (
                          <span className="shrink-0 font-semibold text-brand-ink">
                            {rupees(jarSaved)} saved
                          </span>
                        )}
                      </p>
                    )}
                  </>
                )}
              </Panel>
            ) : (
              <Panel title="The date jar" to="/joy">
                <p className="text-sm text-muted-foreground">
                  Start the jar with your partner and your dates show up here.
                </p>
              </Panel>
            )}
            <Panel
              title="This month's reward score"
              sub="Money counts 40%; health, relationships and the future 20% each."
              to="/"
            >
              {fund.isLoading ? (
                <Loading />
              ) : !score ? (
                <Failed />
              ) : (
                <>
                  <div className="grid grid-cols-2 gap-3">
                    {score.areas.map((a, ai) => {
                      const full = a.score_bps >= 10_000;
                      const colour = full
                        ? "hsl(var(--good))"
                        : hue(AREA_HUES[ai % AREA_HUES.length]);
                      return (
                        <div
                          key={a.area}
                          className="flex flex-col gap-1.5 rounded-xl bg-fill p-3"
                        >
                          <span className="flex items-baseline justify-between text-[14px]">
                            {a.label}
                            <span className="font-semibold tabular-nums" style={{ color: colour }}>
                              {Math.round(a.score_bps / 100)}%
                            </span>
                          </span>
                          <Meter value={a.score_bps / 100} color={colour} className="bg-card" />
                          <span className="text-[12px] text-muted-foreground">
                            {a.raw} of {a.target} points
                          </span>
                        </div>
                      );
                    })}
                  </div>
                  {focus && (
                    <p className="tone-warn m-0 flex items-start gap-2.5 rounded-xl px-3 py-2.5 text-[14px]">
                      <Zap aria-hidden className="mt-0.5 h-4 w-4 shrink-0" />
                      <span>
                        Fastest win: <b className="font-semibold">{focus.label}</b>.{" "}
                        {focus.tip}
                      </span>
                    </p>
                  )}
                </>
              )}
            </Panel>
          </div>
          {trips.length > 0 && (
            <Panel
              title="Getaways the jar could save toward"
              sub="The jar's priced trip ideas, biggest first. Pick one as the jar's savings goal on Kept."
              aside={
                jarSaved > 0 ? (
                  <span className="hidden text-[13px] font-semibold tabular-nums text-brand-ink sm:inline">
                    {rupees(jarSaved)} saved so far
                  </span>
                ) : undefined
              }
              to="/joy/kept"
            >
              <ul className="ledger grid gap-x-8 sm:grid-cols-2">
                {trips.map((t) => (
                  <li
                    key={t.id}
                    className="flex items-baseline justify-between gap-3 border-t border-separator py-2.5 text-[15px]"
                  >
                    <span className="min-w-0 truncate" title={t.title}>
                      {t.title}
                    </span>
                    <span className="shrink-0 tabular-nums">
                      {rupees(t.cost_paise)}
                    </span>
                  </li>
                ))}
              </ul>
            </Panel>
          )}
        </Section>

        <Section id="road" title="The road">
          <Panel
            title="The road ahead"
            sub="Built from the life plan, your goals and the year's payments."
            aside={
              road.data && road.data.pace_all_paise > 0 ? (
                <Tag tone="tint" className="hidden px-3 py-1 sm:inline-flex">
                  All at once: {rupees(road.data.pace_all_paise)} / month
                </Tag>
              ) : undefined
            }
            to="/life"
          >
            {road.isLoading ? (
              <Loading h={240} />
            ) : !road.data ? (
              <Failed />
            ) : (
              <>
                {road.data.pace_all_paise > 0 && (
                  <p className="footnote m-0">
                    <span className="sm:hidden">
                      Saving for all of it at once takes{" "}
                      {rupees(road.data.pace_all_paise)} a month.{" "}
                    </span>
                    {wedding && wedding.per_month_paise > 0 && (
                      <>
                        Of that, the wedding alone needs{" "}
                        {rupees(wedding.per_month_paise)} a month.
                      </>
                    )}
                  </p>
                )}
                <RoadAhead road={road.data} />
              </>
            )}
          </Panel>
        </Section>
      </PageMain>
    </div>
  );
}
