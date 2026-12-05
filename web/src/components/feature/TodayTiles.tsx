import type { ReactNode } from "react";
import { Link } from "react-router-dom";

import { useDashboardHistory, useSummary } from "@/hooks/usePlanner";
import { useHabits } from "@/services/habits";
import { useRewardFund } from "@/services/rewards";
import type { Status } from "@/services/types";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";
import { greeting, weekAhead } from "@/utils/today";

const STATUS_LINE: Record<Status, string> = {
  green: "Money is on pace for this pay period.",
  yellow: "Money is tight this pay period. The list below says what to do.",
  red: "This pay period comes up short. Start with the first thing below.",
};

/** Today's heading: the greeting in display type and one line on how the pay period is going. */
export function TodayGreeting({ together }: { together: boolean }) {
  const { data } = useSummary();
  return (
    <div className="max-w-[640px]">
      <h1 className="font-display text-[40px] leading-[1.04] md:text-[56px] lg:text-[64px]">
        {greeting(new Date(), together)}
      </h1>
      {data && !isBlankSummary(data) && (
        <p className="mt-3 font-display text-lg text-foreground/80 md:text-[21px]">
          {STATUS_LINE[data.status]}
        </p>
      )}
    </div>
  );
}

/** One tile: a label, a big number, a quiet line under it, and a small chart on the right. Links to where it's from. */
function Tile({
  to,
  label,
  value,
  sub,
  chart,
}: {
  to: string;
  label: string;
  value: string;
  sub: string;
  chart?: ReactNode;
}) {
  return (
    <Link
      to={to}
      viewTransition
      className="glass group flex min-h-[104px] items-end justify-between gap-3 rounded-[16px] p-4 text-foreground no-underline transition-colors hover:bg-secondary/40 sm:min-h-[124px] sm:rounded-[18px] sm:p-5"
    >
      <span className="flex min-w-0 flex-col">
        <span className="text-[11px] font-semibold uppercase tracking-[0.08em] text-muted-foreground sm:text-xs">
          {label}
        </span>
        <span className="mt-2 font-display text-[26px] leading-none tabular-nums sm:mt-2.5 sm:text-[34px]">
          {value}
        </span>
        <span className="mt-1.5 text-xs text-muted-foreground sm:text-[13px]">{sub}</span>
      </span>
      {/* The small charts need room: on a phone the tiles sit two abreast without them. */}
      {chart && <span className="hidden self-center sm:block">{chart}</span>}
    </Link>
  );
}

/** A small sage line through the last few months, ending in a dot. */
export function Sparkline({ values }: { values: number[] }) {
  if (values.length < 2) return null;
  const min = Math.min(...values);
  const span = Math.max(...values) - min || 1;
  const pts = values.map((v, i) => [
    2 + (i * 80) / (values.length - 1),
    36 - ((v - min) / span) * 32,
  ]);
  const [lx, ly] = pts[pts.length - 1];
  return (
    <svg width="84" height="40" viewBox="0 0 84 40" aria-hidden className="shrink-0">
      <polyline
        points={pts.map((p) => p.join(",")).join(" ")}
        fill="none"
        stroke="hsl(var(--sage))"
        strokeWidth="2"
        strokeLinejoin="round"
        strokeLinecap="round"
      />
      <circle cx={lx} cy={ly} r="3" fill="hsl(var(--sage))" />
    </svg>
  );
}

/** A ring that fills to `done / total`. */
export function Ring({ done, total, label }: { done: number; total: number; label: string }) {
  const c = 2 * Math.PI * 26;
  const part = total > 0 ? Math.min(1, done / total) : 0;
  return (
    <svg width="64" height="64" viewBox="0 0 64 64" role="img" aria-label={label} className="shrink-0 self-center">
      <circle cx="32" cy="32" r="26" fill="none" stroke="hsl(var(--chip))" strokeWidth="6" />
      <circle
        cx="32"
        cy="32"
        r="26"
        fill="none"
        stroke="hsl(var(--sage))"
        strokeWidth="6"
        strokeLinecap="round"
        strokeDasharray={`${(part * c).toFixed(1)} ${c.toFixed(1)}`}
        transform="rotate(-90 32 32)"
      />
    </svg>
  );
}

/** Rising bars, the latest darkest: recent monthly scores out of 100. */
export function ScoreBars({ scores }: { scores: number[] }) {
  if (scores.length === 0) return null;
  return (
    <svg width="70" height="44" viewBox="0 0 70 44" aria-hidden className="shrink-0">
      {scores.map((s, i) => {
        const h = Math.max(4, (Math.min(100, s) / 100) * 44);
        const x = 70 - (scores.length - i) * 12 + 2;
        return (
          <rect
            key={i}
            x={x}
            y={44 - h}
            width="8"
            height={h}
            rx="2"
            fill="hsl(var(--sage))"
            opacity={0.35 + (0.65 * (i + 1)) / scores.length}
          />
        );
      })}
    </svg>
  );
}

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** The four tiles at the top of Today: net worth, the week ahead, habits, and this month's reward score. Safe to spend has the big card below. */
export function TodayTiles() {
  const { data: summary } = useSummary();
  const { data: history } = useDashboardHistory(6);
  const { data: habits } = useHabits();
  const { data: fund } = useRewardFund();

  const tiles: ReactNode[] = [];
  // Before the plan is set up there is nothing honest to show: the setup steps below say what to do.
  if (summary && isBlankSummary(summary)) return null;

  const months = history?.months ?? [];
  const latest = months.at(-1);
  if (latest) {
    const first = months[0].net_worth_paise;
    const change = latest.net_worth_paise - first;
    tiles.push(
      <Tile
        key="worth"
        to="/money"
        label="Net worth"
        value={formatWholeINR(latest.net_worth_paise)}
        sub={
          months.length < 2 || change === 0
            ? "about the same as before"
            : `${change > 0 ? "up" : "down"} ${formatWholeINR(Math.abs(change))} in ${plural(months.length - 1, "month", "months")}`
        }
        chart={<Sparkline values={months.map((m) => m.net_worth_paise)} />}
      />,
    );
  }

  if (summary) {
    const { dates, bills } = weekAhead(summary, new Date());
    tiles.push(
      <Tile
        key="week"
        to="/joy/year"
        label="This week"
        value={plural(dates, "date", "dates")}
        sub={bills === 0 ? "and no bills due" : `and ${plural(bills, "bill", "bills")} due`}
      />,
    );
  }

  if (habits && habits.habits.length > 0) {
    const ok = habits.habits.filter((h) => h.status === "ok").length;
    const total = habits.habits.length;
    const overdue = habits.habits.filter((h) => h.status === "overdue").length;
    tiles.push(
      <Tile
        key="habits"
        to="/week"
        label="Habits"
        value={`${ok} / ${total}`}
        sub={overdue === 0 ? "nothing overdue" : `${overdue} overdue`}
        chart={<Ring done={ok} total={total} label={`${ok} of ${total} habits on track`} />}
      />,
    );
  }

  if (fund) {
    const now = Math.round(fund.this_month.score.score_bps / 100);
    // Settled months come newest first; the bars read oldest to newest, ending on this month.
    const past = fund.months.slice(0, 5).reverse().map((m) => Math.round(m.score_bps / 100));
    tiles.push(
      <Tile
        key="score"
        to="/cards#rewards"
        label="Month so far"
        value={String(now)}
        sub={`reward score, ${plural(fund.this_month.days_left, "day", "days")} left`}
        chart={<ScoreBars scores={[...past, now]} />}
      />,
    );
  }

  if (tiles.length === 0) return null;
  return (
    <section
      aria-label="At a glance"
      className="grid w-full grid-cols-2 gap-3 sm:gap-4 xl:grid-cols-4"
    >
      {tiles}
    </section>
  );
}
