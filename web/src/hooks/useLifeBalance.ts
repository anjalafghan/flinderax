import type { RadarAxis } from "@/components/feature/today/BalanceRadar";
import { useCards } from "@/hooks/useCards";
import { useDashboardHistory, useSummary } from "@/hooks/usePlanner";
import { useComingUp } from "@/services/comingUp";
import { useDiet } from "@/services/diet";
import { useHabits } from "@/services/habits";
import { isBlankSummary } from "@/utils/setup";
import { daysBetween } from "@/utils/planner";

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/**
 * Everything Today knows about the four corners of life, read once and shared by the pillars and
 * the balance radar. Each figure is measured against its own target and is null until there is data.
 */
export function useLifeBalance() {
  const { data: summary } = useSummary();
  const { data: history } = useDashboardHistory(6);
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

  const months = history?.months ?? [];
  const latest = months.at(-1);
  const change = latest && months.length > 1 ? latest.net_worth_paise - months[0].net_worth_paise : 0;

  const people = (coming ?? []).filter((i) => i.kind === "date" || i.kind === "birthday" || i.kind === "follow_up");
  const due = (cards ?? []).reduce((t, c) => t + c.last_total_due_paise, 0);

  // Card use: the share of the limits in use, across cards that have one.
  const limited = (history?.cards ?? []).filter((c) => c.limit_paise && c.limit_paise > 0);
  const used = limited.reduce((t, c) => t + Math.max(0, c.outstanding_paise), 0);
  const limit = limited.reduce((t, c) => t + (c.limit_paise ?? 0), 0);
  const utilization = limit > 0 ? used / limit : null;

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

  const axes: RadarAxis[] = [
    { label: "Money", value: pace, says: pace === null ? "not set up" : `${Math.round(pace * 100)}% of pace` },
    { label: "Food", value: healthPct === null ? null : healthPct / 100, says: healthPct === null ? "no food habit yet" : `${healthPct}% of this week's goals` },
    { label: "Rhythms", value: list.length ? ok / list.length : null, says: list.length ? `${ok} of ${list.length} on track` : "none yet" },
    { label: "Circle", value: coming ? Math.min(1, people.length / 2) : null, says: plural(people.length, "plan", "plans") + " in two weeks" },
    {
      label: "Cards",
      value: utilization === null ? null : utilization <= 0.3 ? 1 : Math.max(0, 1 - (utilization - 0.3) / 0.7),
      says: utilization === null ? "no card limits set" : `${Math.round(utilization * 100)}% of limits in use`,
    },
  ];

  return { summary, months, latest, change, list, ok, healthPct, people, due, cards, diet, axes };
}

