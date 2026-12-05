import type { DashboardSummary } from "@/services/types";

/** The time-of-day greeting, plus "both of you" for a couple. */
export function greeting(now: Date, together: boolean): string {
  const h = now.getHours();
  const part = h < 12 ? "Good morning" : h < 17 ? "Good afternoon" : "Good evening";
  return together ? `${part}, both of you.` : `${part}.`;
}

const DAY = 86_400_000;

/** What's ahead in the next week: planned dates first, then bills and card dues. */
export function weekAhead(summary: DashboardSummary, today: Date) {
  const end = today.getTime() + 7 * DAY;
  const soon = summary.upcoming.filter((u) => new Date(`${u.date}T00:00:00`).getTime() <= end);
  const dates = soon.filter((u) => u.kind === "planned_date").length;
  const bills = soon.length - dates;
  return { dates, bills };
}
