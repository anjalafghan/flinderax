import type { RadarAxis } from "@/components/feature/today/BalanceRadar";
import { useCards } from "@/hooks/useCards";
import { useDashboardHistory, useSummary } from "@/hooks/usePlanner";
import { useComingUp } from "@/services/comingUp";
import { useDiet } from "@/services/diet";
import { useHabits } from "@/services/habits";
import { isBlankSummary } from "@/utils/setup";
import { plural } from "@/utils/spending";
import { daysBetween } from "@/utils/planner";
import { formatCompactINR } from "@/utils/money";

/**
 * Everything Today knows about the four corners of life, read once and shared by the pillars and
 * the balance radar. Each figure is measured against its own target and is null until there is data.
 */
export function useLifeBalance() {
  const { data: summary } = useSummary();
  // The same twelve months the net-worth chart reads (one request), of which the balance uses six.
  const { data: history } = useDashboardHistory(12);
  const { data: coming } = useComingUp();
  const { data: diet } = useDiet();
  const { data: habits } = useHabits();
  const { data: cards } = useCards();

  const list = habits?.habits ?? [];
  const ok = list.filter((h) => h.status === "ok").length;

  const active = (diet?.habits ?? []).filter((h) => h.active && h.target_days > 0);
  const target = active.reduce((a, h) => a + h.target_days, 0);
  const hit = active.reduce(
    (a, h) => a + Math.min(h.target_days, diet?.week.entries.find((e) => e.habit_id === h.id)?.days_hit ?? 0),
    0,
  );
  const healthPct = target > 0 ? Math.round((hit / target) * 100) : null;

  const months = (history?.months ?? []).slice(-6);
  const latest = months.at(-1);
  const change = latest && months.length > 1 ? latest.net_worth_paise - months[0].net_worth_paise : 0;

  const people = (coming ?? []).filter((i) => i.kind === "date" || i.kind === "birthday" || i.kind === "follow_up");
  const due = (cards ?? []).reduce((t, c) => t + c.last_total_due_paise, 0);

  // Money pace: how much of the allowance is left against how much of the period is left.
  let pace: number | null = null;
  if (summary && !isBlankSummary(summary)) {
    const total = Math.max(1, daysBetween(summary.period_start, summary.until));
    const timeLeft = summary.days_left / total;
    if (summary.spending.tracked && summary.spending.allowance_paise > 0 && timeLeft > 0) {
      pace = Math.min(1, Math.max(0, summary.spending.left_paise) / summary.spending.allowance_paise / timeLeft);
    } else {
      pace = { green: 1, yellow: 0.6, red: 0.3 }[summary.status];
    }
  }

  // Money: where net worth stands against its best month of the last six.
  const best = months.length ? Math.max(...months.map((m) => m.net_worth_paise)) : 0;
  const money = latest && best > 0 ? Math.max(0, latest.net_worth_paise) / best : null;
  // Dates: how much of this month's Dates money is still there.
  const dpot = summary && !isBlankSummary(summary) ? summary.spending.dates : null;
  const dates = dpot && dpot.allowance_paise > 0 ? Math.max(0, dpot.left_paise) / dpot.allowance_paise : null;
  const pct = (v: number | null) => (v === null ? "–" : `${Math.round(v * 100)}%`);

  // Clockwise from the top, as the mockup draws it: Money, Rhythms, Food, Dates, Circle, Pace.
  const axes: RadarAxis[] = [
    { label: "Money", value: money, short: latest ? formatCompactINR(latest.net_worth_paise) : "–", says: latest ? `net worth ${formatCompactINR(latest.net_worth_paise)}, ${pct(money)} of its best month` : "no balances yet" },
    { label: "Rhythms", value: list.length ? ok / list.length : null, short: list.length ? `${ok}/${list.length}` : "–", says: list.length ? `${ok} of ${list.length} on track` : "none yet" },
    { label: "Food", value: healthPct === null ? null : healthPct / 100, short: healthPct === null ? "–" : `${healthPct}%`, says: healthPct === null ? "no food habit yet" : `${healthPct}% of this week's goals` },
    { label: "Dates", value: dates, short: pct(dates), says: dates === null ? "no Dates money this month" : `${pct(dates)} of this month's Dates money left` },
    { label: "Circle", value: coming ? Math.min(1, people.length / 2) : null, short: String(people.length), says: plural(people.length, "plan", "plans") + " in two weeks" },
    { label: "Pace", value: pace, short: pct(pace), says: pace === null ? "not set up" : `${pct(pace)} of pace` },
  ];

  return { summary, months, latest, change, list, ok, healthPct, people, due, cards, diet, axes };
}


export type LifeBalanceData = ReturnType<typeof useLifeBalance>;
