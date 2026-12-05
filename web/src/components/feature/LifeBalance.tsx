import type { ReactNode } from "react";
import { Link } from "react-router-dom";
import { HeartPulse, LineChart, Sprout, Users, type LucideIcon } from "lucide-react";

import { Ring } from "@/components/ui/ring";
import { CountOdometer } from "@/components/feature/life/flair";
import { Milestone } from "@/components/feature/Milestone";
import { useDashboardHistory, useSummary } from "@/hooks/usePlanner";
import { useComingUp } from "@/services/comingUp";
import { useDiet } from "@/services/diet";
import { useHabits } from "@/services/habits";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";
import { localIsoDate } from "@/utils/planner";

/** A small line through the last few months, ending in a dot. */
export function Sparkline({ values, color = "hsl(var(--tint))" }: { values: number[]; color?: string }) {
  if (values.length < 2) return null;
  const min = Math.min(...values);
  const span = Math.max(...values) - min || 1;
  const pts = values.map((v, i) => [2 + (i * 60) / (values.length - 1), 26 - ((v - min) / span) * 22]);
  const [lx, ly] = pts[pts.length - 1];
  return (
    <svg width="64" height="30" viewBox="0 0 64 30" aria-hidden className="shrink-0">
      <polyline
        points={pts.map((p) => p.join(",")).join(" ")}
        fill="none"
        stroke={color}
        strokeWidth="2"
        strokeLinejoin="round"
        strokeLinecap="round"
      />
      <circle cx={lx} cy={ly} r="3" fill={color} />
    </svg>
  );
}

/** One quarter of the strip: what it is, one figure, what the figure means, and a small drawing. */
function Pillar({
  to,
  icon: Icon,
  color,
  name,
  figure,
  caption,
  art,
}: {
  to: string;
  icon: LucideIcon;
  color: string;
  name: string;
  figure: ReactNode;
  caption: string;
  art?: ReactNode;
}) {
  return (
    <li className="min-w-0">
      <Link
        to={to}
        viewTransition
        className="flex h-full flex-col gap-3 p-4 text-foreground no-underline hover:bg-fill/40 active:bg-fill sm:p-5"
      >
        <span className="flex items-center gap-2">
          <span
            aria-hidden
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-[7px] text-white"
            style={{ background: color }}
          >
            <Icon className="h-3.5 w-3.5" strokeWidth={2.2} />
          </span>
          <span className="truncate text-[13px] font-semibold">{name}</span>
        </span>
        <span className="mt-auto flex items-end justify-between gap-2">
          <span className="flex min-w-0 flex-col">
            <span className="font-rounded text-[26px] font-semibold leading-8 tracking-[-0.02em] tabular-nums">{figure}</span>
            <span className="line-clamp-2 text-[13px] leading-[18px] text-muted-foreground">{caption}</span>
          </span>
          {art}
        </span>
      </Link>
    </li>
  );
}

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}


/**
 * Life in balance: money, people, health and growth, one figure each, side by side. Each quarter
 * links to where its detail lives and only says what is true; until there is data it says how to
 * start. Hidden before the money plan is set up, where the setup steps say what to do.
 */
export function LifeBalance() {
  const { data: summary } = useSummary();
  const { data: history } = useDashboardHistory(6);
  const { data: coming } = useComingUp();
  const { data: diet } = useDiet();
  const { data: habits } = useHabits();

  // Growth: every rhythm on track is worth a moment, once a month.
  const list = habits?.habits ?? [];
  const ok = list.filter((h) => h.status === "ok").length;
  const allOk = list.length >= 3 && ok === list.length;

  // Health: days hit this week against the targets of the active food habits.
  const active = (diet?.habits ?? []).filter((h) => h.active && h.target_days > 0);
  const target = active.reduce((a, h) => a + h.target_days, 0);
  const hit = active.reduce(
    (a, h) => a + Math.min(h.target_days, diet?.week.entries.find((e) => e.habit_id === h.id)?.days_hit ?? 0),
    0,
  );
  const healthPct = target > 0 ? Math.round((hit / target) * 100) : null;

  if (!summary || isBlankSummary(summary)) return null;

  const months = history?.months ?? [];
  const latest = months.at(-1);
  const change = latest && months.length > 1 ? latest.net_worth_paise - months[0].net_worth_paise : 0;

  const people = (coming ?? []).filter((i) => i.kind === "date" || i.kind === "birthday" || i.kind === "follow_up");
  const dates = people.filter((i) => i.kind === "date").length;
  const birthdays = people.filter((i) => i.kind === "birthday").length;
  const followUps = people.filter((i) => i.kind === "follow_up").length;
  const peopleCaption =
    people.length === 0
      ? "Nothing planned in two weeks"
      : [
          dates && plural(dates, "date", "dates"),
          birthdays && plural(birthdays, "birthday", "birthdays"),
          followUps && plural(followUps, "catch-up", "catch-ups"),
        ]
          .filter(Boolean)
          .join(", ");

  return (
    <section aria-labelledby="balance-h" className="@container">
      <Milestone id={allOk ? `habits:all:${localIsoDate().slice(0, 7)}` : null} reached={allOk} />
      <Milestone id={diet ? `diet:${diet.week.week_start}` : null} reached={healthPct === 100} />
      <h2 id="balance-h" className="section-head">
        Life in balance
      </h2>
      <ul className="glass m-0 grid list-none grid-cols-2 overflow-hidden rounded-2xl p-0 @2xl:grid-cols-4 [&>li]:shadow-[inset_0.5px_0.5px_0_hsl(var(--separator))]">
        <Pillar
          to="/money"
          icon={LineChart}
          color="hsl(var(--sys-green))"
          name="Money"
          figure={latest ? formatWholeINR(latest.net_worth_paise) : "Not yet"}
          caption={
            !latest
              ? "Add a balance to start"
              : change === 0
                ? "Net worth, steady"
                : `Net worth ${change > 0 ? "up" : "down"} ${formatWholeINR(Math.abs(change))}`
          }
          art={<Sparkline values={months.map((m) => m.net_worth_paise)} color="hsl(var(--sys-green))" />}
        />
        <Pillar
          to="/people"
          icon={Users}
          color="hsl(var(--sys-pink))"
          name="People"
          figure={
            <>
              <CountOdometer value={people.length} /> <span className="text-[17px] font-medium">coming</span>
            </>
          }
          caption={peopleCaption}
        />
        <Pillar
          to="/health"
          icon={HeartPulse}
          color="hsl(var(--sys-orange))"
          name="Health"
          figure={healthPct === null ? "Not yet" : `${healthPct}%`}
          caption={healthPct === null ? "Pick a food habit to track" : "Of this week's food goals"}
          art={
            healthPct === null ? undefined : (
              <Ring value={healthPct} size={40} thickness={14} color="hsl(var(--sys-orange))" label={`${healthPct}% of this week's food goals`} />
            )
          }
        />
        <Pillar
          to="/week"
          icon={Sprout}
          color="hsl(var(--sys-blue))"
          name="Growth"
          figure={list.length === 0 ? "Not yet" : `${ok} / ${list.length}`}
          caption={list.length === 0 ? "Rhythms appear as you add data" : "Rhythms on track"}
          art={
            list.length === 0 ? undefined : (
              <Ring value={(ok / list.length) * 100} size={40} thickness={14} color="hsl(var(--sys-blue))" label={`${ok} of ${list.length} rhythms on track`} />
            )
          }
        />
      </ul>
    </section>
  );
}
