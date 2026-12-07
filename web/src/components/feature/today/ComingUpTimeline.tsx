import { Chip, Panel } from "@/components/ui/panel";
import type { DashboardSummary, UpcomingItem } from "@/services/types";
import { formatDay } from "@/utils/dates";
import { formatWholeINR } from "@/utils/money";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { cn } from "@/utils/cn";

/** Each kind of thing keeps one tonal chip, as in the mockup's timeline. */
const SHADE: Record<UpcomingItem["kind"], 1 | 2 | 3 | 4> = {
  commitment: 2,
  card_due: 3,
  card_bill: 3,
  planned_date: 4,
};

/** The day halfway between two ISO dates. */
function midway(a: string, b: string): string {
  const [y, m, d] = a.split("-").map(Number);
  return localIsoDate(new Date(y, m - 1, d + Math.round(daysBetween(a, b) / 2)));
}

/**
 * The pay period as a timeline: one row per thing that leaves before payday, its chip placed along the
 * period by its day, then payday itself, with the period's dates underneath.
 */
export function ComingUpTimeline({ summary, className }: { summary: DashboardSummary; className?: string }) {
  const today = localIsoDate();
  const start = summary.period_start;
  const items = summary.upcoming.filter((u) => u.date >= today && u.date <= summary.until).slice(0, 4);
  const span = Math.max(1, daysBetween(start, summary.until));
  // How far along the row a chip starts: by its day, kept short of the end so the chip fits.
  const at = (iso: string) => `${Math.max(0, Math.min(42, (daysBetween(start, iso) / span) * 42))}%`;
  const rows = [
    ...items.map((u) => ({
      key: `${u.kind}-${u.date}-${u.label}`,
      label: u.label,
      date: u.date,
      chip: `${formatDay(u.date)} · ${formatWholeINR(u.amount_paise)}`,
      shade: SHADE[u.kind],
    })),
    {
      key: "payday",
      label: "Payday",
      date: summary.until,
      chip: `${formatDay(summary.until)}${summary.next_income ? ` · ${summary.next_income.label.split(" ")[0]}` : ""}`,
      shade: 1 as const,
    },
  ];

  return (
    <Panel aria-labelledby="cu-h" className={cn("flex flex-col justify-between gap-3 md:gap-4", className)}>
      <h3 id="cu-h" className="m-0 text-card-title text-foreground">
        Pay period &amp; coming up
      </h3>
      <ul className="m-0 flex list-none flex-col gap-2.5 p-0 md:gap-3.5">
        {rows.map((r) => (
          <li key={r.key} className="grid grid-cols-12 items-center gap-2">
            <span className="col-span-4 truncate text-body-sm text-muted-foreground">{r.label}</span>
            <span className="col-span-8 flex h-6 min-w-0 items-center" style={{ paddingLeft: at(r.date) }}>
              <Chip shade={r.shade} className="whitespace-nowrap rounded-input py-0.5">
                {r.chip}
              </Chip>
            </span>
          </li>
        ))}
      </ul>
      <div className="grid grid-cols-12 border-t border-separator pt-2" aria-hidden>
        <div className="col-span-4" />
        <div className="col-span-8 flex justify-between font-mono text-label-sm tabular-nums text-muted-foreground">
          <span>{formatDay(start)}</span>
          <span>{formatDay(today)}</span>
          <span>{formatDay(midway(today, summary.until))}</span>
          <span>{formatDay(summary.until)}</span>
        </div>
      </div>
    </Panel>
  );
}
