import { useState } from "react";
import { BadgeCheck, Gift, ListPlus, Star } from "lucide-react";

import { Header } from "@/components/layout/Header";
import { PageMain } from "@/components/layout/PageMain";
import { Retry } from "@/components/ui/retry";
import { Button } from "@/components/ui/button";
import { Bar, Chip, Eyebrow, Panel } from "@/components/ui/panel";
import { segBarClass, segItemClass } from "@/components/ui/segmented";
import {
  DisciplineCard,
  FundCard,
  Milestones,
  NewDisciplineDialog,
  RewardDialog,
  StarMenu,
} from "@/components/feature/discipline/parts";
import { plural } from "@/components/feature/discipline/util";
import { useDiscipline, type Discipline, type DisciplineOverview } from "@/services/discipline";
import { useRewardFund, type FundOut } from "@/services/rewards";
import { formatINR, formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

type Filter = "all" | "weekly" | "daily" | "abstain";

const FILTERS: { id: Filter; label: string; test: (d: Discipline) => boolean }[] = [
  { id: "all", label: "All", test: () => true },
  { id: "weekly", label: "N× a week", test: (d) => d.kind === "days" && d.per_week < 7 },
  { id: "daily", label: "Daily", test: (d) => d.kind === "days" && d.per_week === 7 },
  { id: "abstain", label: "Abstain · Auto", test: (d) => d.kind === "abstain" },
];

/** ISO week number: "Week 50". */
function isoWeek(iso: string): number {
  const d = new Date(`${iso}T00:00:00Z`);
  const day = (d.getUTCDay() + 6) % 7;
  d.setUTCDate(d.getUTCDate() - day + 3);
  const firstThursday = new Date(Date.UTC(d.getUTCFullYear(), 0, 4));
  return 1 + Math.round(((d.getTime() - firstThursday.getTime()) / 86_400_000 - 3 + ((firstThursday.getUTCDay() + 6) % 7)) / 7);
}

const CARD = "flex h-full flex-col justify-between gap-4 p-5";

/** The monthly reward fund (money for the month's four areas), as it stands this month. */
function MonthlyFundCard({ fund }: { fund: FundOut | undefined }) {
  if (!fund) {
    return (
      <Panel as="article" className={CARD}>
        <Eyebrow>Monthly reward fund</Eyebrow>
        <p className="m-0 text-body-sm text-muted-foreground">Loading this month…</p>
      </Panel>
    );
  }
  const s = fund.this_month.score;
  const max = fund.max_payout_paise;
  const focus = s.areas.find((a) => a.area === s.focus);
  return (
    <Panel as="article" className={CARD}>
      <div className="flex flex-col gap-1">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <Eyebrow className="whitespace-nowrap">Monthly reward fund</Eyebrow>
          {focus && <Chip className="py-0.5 text-accent-amber">Next: {focus.label}</Chip>}
        </div>
        <div className="mt-1 flex items-baseline gap-2">
          <p className="m-0 whitespace-nowrap font-metric text-metric-xl tabular-nums text-foreground">{formatINR(s.earned_paise)}</p>
          <span className="whitespace-nowrap font-mono text-body-sm tabular-nums text-muted-foreground">/ {formatINR(max)} cap</span>
        </div>
      </div>
      <Bar pct={max > 0 ? (s.earned_paise / max) * 100 : 0} accent="emerald" className="h-2" />
      <div className="grid grid-cols-2 gap-2 text-body-sm">
        {s.areas.map((a) => {
          const share = Math.round((max * a.weight_bps * a.score_bps) / 100_000_000 / 100) * 100;
          return (
            <div key={a.area} className="flex items-center justify-between gap-2 rounded-sm bg-raised px-2.5 py-1.5">
              <span className="truncate text-muted-foreground">{a.label}</span>
              <span className={cn("font-mono tabular-nums", a.score_bps >= 9000 ? "text-accent-emerald" : "text-foreground")}>{formatWholeINR(share)}</span>
            </div>
          );
        })}
      </div>
    </Panel>
  );
}

function WeeksCard({ o }: { o: DisciplineOverview }) {
  const kept = o.disciplines.filter((d) => d.this_week.kept).length;
  const best = Math.max(0, ...o.disciplines.map((d) => d.best_run));
  const auto = o.disciplines.some((d) => d.kind === "abstain");
  return (
    <Panel as="article" className={CARD}>
      <div className="flex items-start justify-between gap-3">
        <div>
          <Eyebrow className="whitespace-nowrap">Weeks kept · this week</Eyebrow>
          <div className="mt-1 flex items-baseline gap-2">
            <p className="m-0 whitespace-nowrap font-metric text-metric-xl tabular-nums text-foreground">
              {kept} of {o.disciplines.length}
            </p>
            <span className="whitespace-nowrap text-body-sm text-muted-foreground">kept so far</span>
          </div>
        </div>
        <BadgeCheck className="h-6 w-6 text-accent-blue" aria-hidden />
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Chip>{plural(o.quarter_kept, "wk")} kept this quarter</Chip>
        <Chip className="text-muted-foreground">Best: {plural(best, "wk")}</Chip>
        {o.full_run > 0 && <Chip className="text-accent-emerald">{plural(o.full_run, "full week")} in a row</Chip>}
      </div>
      <p className="m-0 text-body-sm text-muted-foreground">
        {auto
          ? "Days read from your bank texts count alongside the ones you tick."
          : "A week is kept once you reach its days, not only by a perfect streak."}
      </p>
    </Panel>
  );
}

function ReadyCard({ o }: { o: DisciplineOverview }) {
  const ready = o.rewards.filter((r) => r.state === "earned");
  const owedToMe = o.rewards.filter((r) => r.kind === "partner" && r.state === "claimed" && !r.done_on);
  const rows = [
    ...ready.map((r) => ({ id: r.reward_id, name: r.name, right: `${r.weeks_target}/${r.weeks_target} wks`, tone: "text-accent-emerald" })),
    ...owedToMe.map((r) => ({ id: r.reward_id, name: `${r.name} (${o.partner_name ?? "partner"})`, right: "Owed", tone: "text-blush" })),
    ...o.owed_by_me.map((r) => ({ id: r.reward_id, name: `${r.name}, you owe`, right: "To give", tone: "text-blush" })),
  ].slice(0, 3);
  return (
    <Panel as="article" className={CARD}>
      <div className="flex items-start justify-between gap-3">
        <div>
          <Eyebrow className="whitespace-nowrap">Ready to claim</Eyebrow>
          <div className="mt-1 flex items-baseline gap-2">
            <p className="m-0 whitespace-nowrap font-metric text-metric-xl tabular-nums text-foreground">{ready.length} unlocked</p>
            {o.owed_by_me.length > 0 && <span className="whitespace-nowrap text-body-sm text-blush">{o.owed_by_me.length} you owe</span>}
          </div>
        </div>
        <Chip className="text-accent-amber" aria-label={`${o.stars.balance} stars`}>
          <Star className="h-4 w-4 fill-current" aria-hidden />
          {o.stars.balance}
        </Chip>
      </div>
      {rows.length > 0 ? (
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {rows.map((r) => (
            <li key={r.id} className="flex items-center justify-between gap-2 rounded-sm border border-separator bg-raised px-3 py-2">
              <span className="truncate text-label-sm text-foreground">{r.name}</span>
              <span className={cn("shrink-0 font-mono text-label-sm", r.tone)}>{r.right}</span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="m-0 text-body-sm text-muted-foreground">Nothing unlocked yet. Keep this week and check back.</p>
      )}
    </Panel>
  );
}

function Overview({ o, fund }: { o: DisciplineOverview; fund: FundOut | undefined }) {
  const [filter, setFilter] = useState<Filter>("all");
  const [newOpen, setNewOpen] = useState(false);
  const [rewardOpen, setRewardOpen] = useState(false);
  const open = o.disciplines.filter((d) => !d.this_week.kept).length;
  const shown = o.disciplines.filter(FILTERS.find((f) => f.id === filter)!.test);
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="page-title m-0">Rewards &amp; Disciplines</h1>
          <Chip className="text-muted-foreground">Week {isoWeek(o.today)} · {new Date(`${o.today}T00:00:00`).toLocaleDateString("en-IN", { month: "short" })}</Chip>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button onClick={() => setNewOpen(true)}>
            <ListPlus className="h-4 w-4" aria-hidden />
            New discipline
          </Button>
          <Button variant="solid" onClick={() => setRewardOpen(true)}>
            <Gift className="h-4 w-4" aria-hidden />
            Pre-commit reward
          </Button>
        </div>
      </div>

      <section aria-label="Rewards overview" className="flex flex-col gap-5">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h2 className="m-0 text-hero-title text-foreground">Consistency pays, trust-first</h2>
            <p className="m-0 mt-1 max-w-2xl text-body-md text-muted-foreground">
              Hit your weekly target to count a week kept. One let-off per discipline each month keeps travel or sick days from breaking
              your progress.
            </p>
          </div>
          {o.disciplines.length > 0 && (
            <span className="inline-flex items-center gap-2 rounded-input border border-separator bg-card px-3.5 py-2">
              <span aria-hidden className={cn("h-2 w-2 rounded-pill", open === 0 ? "bg-accent-emerald" : "bg-accent-amber")} />
              <span className="text-label-sm text-foreground">
                {open === 0 ? "Every discipline kept this week" : `${plural(open, "discipline")} still open this week`}
              </span>
            </span>
          )}
        </div>
        <div className="grid items-stretch gap-4 lg:grid-cols-3">
          <MonthlyFundCard fund={fund} />
          <WeeksCard o={o} />
          <ReadyCard o={o} />
        </div>
      </section>

      <section aria-label="Your disciplines" className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex flex-wrap items-baseline gap-3">
            <h2 className="m-0 text-section-title text-foreground">Your disciplines</h2>
            <span className="text-body-sm text-muted-foreground">One tap to check in</span>
          </div>
          {o.disciplines.length > 0 && (
            <div role="tablist" aria-label="Filter disciplines" className={cn(segBarClass, "gap-1")}>
              {FILTERS.map((f) => (
                <button
                  key={f.id}
                  type="button"
                  role="tab"
                  aria-selected={filter === f.id}
                  className={segItemClass(filter === f.id)}
                  onClick={() => setFilter(f.id)}
                >
                  {f.id === "all" ? `All (${o.disciplines.length})` : f.label}
                </button>
              ))}
            </div>
          )}
        </div>
        {o.disciplines.length === 0 ? (
          <Panel className="flex flex-col items-start gap-3 p-5">
            <p className="m-0 text-body-md text-muted-foreground">
              Pick one or two things to hold yourself to each week: the gym four times, reading daily, no food delivery (read from your
              bank texts). A week counts once you reach its days.
            </p>
            <Button variant="solid" onClick={() => setNewOpen(true)}>
              <ListPlus className="h-4 w-4" aria-hidden />
              Start your first
            </Button>
          </Panel>
        ) : shown.length === 0 ? (
          <p className="m-0 text-body-sm text-muted-foreground">None of that kind yet.</p>
        ) : (
          <div className="grid items-stretch gap-4 md:grid-cols-2">
            {shown.map((d) => (
              <DisciplineCard key={d.discipline_id} d={d} o={o} />
            ))}
          </div>
        )}
      </section>

      <section aria-label="Rewards and privileges" className="grid items-start gap-6 lg:grid-cols-12">
        <div className="lg:col-span-7">
          <Milestones o={o} onAdd={() => setRewardOpen(true)} />
        </div>
        <div className="flex flex-col gap-6 lg:col-span-5">
          <StarMenu o={o} />
          <FundCard key={o.fund.monthly_paise ?? "none"} fund={o.fund} />
        </div>
      </section>

      <NewDisciplineDialog open={newOpen} onClose={() => setNewOpen(false)} o={o} />
      <RewardDialog open={rewardOpen} onClose={() => setRewardOpen(false)} o={o} />
    </>
  );
}

/** Rewards & Disciplines: what you hold yourself to each week, and what keeping it earns. */
export default function RewardsPage() {
  const q = useDiscipline();
  const fund = useRewardFund();
  return (
    <div className="min-h-screen text-foreground">
      <Header />
      <PageMain className="page stack">
        {q.isLoading && <div className="h-64 animate-pulse rounded-card bg-raised" aria-label="Loading your rewards" />}
        {q.isError && !q.data && <Retry message="Couldn't load your rewards." onRetry={() => void q.refetch()} />}
        {q.data && <Overview o={q.data} fund={fund.data} />}
      </PageMain>
    </div>
  );
}
