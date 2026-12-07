import { Eyebrow, Panel } from "@/components/ui/panel";
import type { DashboardSummary, UpcomingItem } from "@/services/types";
import { formatDay } from "@/utils/dates";
import { formatWholeINR } from "@/utils/money";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { cn } from "@/utils/cn";

const KIND: Record<UpcomingItem["kind"], { label: string; dot: string }> = {
  commitment: { label: "Bill", dot: "bg-accent-red" },
  card_due: { label: "Card due", dot: "bg-foreground" },
  card_bill: { label: "Card bill", dot: "bg-foreground" },
  planned_date: { label: "Date", dot: "bg-blush" },
};

/**
 * What leaves before payday, on the pay period's own line: today at the left edge of what's left,
 * payday at the right, each item placed on its day. The list under it says the same in words.
 */
export function ComingUpTimeline({ summary, className }: { summary: DashboardSummary; className?: string }) {
  const today = localIsoDate();
  const items = summary.upcoming.filter((u) => u.date >= today && u.date <= summary.until).slice(0, 6);
  const span = Math.max(1, daysBetween(today, summary.until));
  const at = (iso: string) => Math.max(0, Math.min(100, (daysBetween(today, iso) / span) * 100));

  return (
    <Panel aria-labelledby="cu-h" className={cn("flex flex-col gap-4", className)}>
      <div className="flex items-start justify-between gap-3">
        <Eyebrow dot="red" id="cu-h">
          Before payday
        </Eyebrow>
        <span className="font-mono text-[12px] font-semibold tabular-nums text-muted-foreground">
          {formatWholeINR(items.reduce((t, u) => t + u.amount_paise, 0))}
        </span>
      </div>

      {items.length === 0 ? (
        <p className="m-0 text-[13px] text-muted-foreground">Nothing else leaves before {formatDay(summary.until)}.</p>
      ) : (
        <>
          <div className="relative mx-1 mt-2 h-8" aria-hidden>
            <span className="absolute inset-x-0 top-1/2 h-px bg-separator" />
            <span className="absolute left-0 top-1/2 h-2.5 w-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-accent-blue ring-2 ring-card" />
            {items.map((u, i) => (
              <span
                key={`${u.date}-${u.label}-${i}`}
                title={`${u.label}, ${formatDay(u.date)}`}
                className={cn("absolute top-1/2 h-2 w-2 -translate-x-1/2 -translate-y-1/2 rounded-full ring-2 ring-card", KIND[u.kind].dot)}
                style={{ left: `${at(u.date)}%` }}
              />
            ))}
            <span className="absolute right-0 top-1/2 h-3 w-px -translate-y-1/2 bg-foreground" />
          </div>
          <div className="-mt-2 flex justify-between font-mono text-[10px] uppercase tracking-[0.06em] text-muted-foreground" aria-hidden>
            <span>Today</span>
            <span>Payday</span>
          </div>
          <ul className="m-0 flex list-none flex-col p-0">
            {items.map((u, i) => (
              <li key={`${u.date}-${u.label}-${i}`} className="flex items-center gap-3 border-t border-separator py-2 first:border-t-0">
                <span className="inline-flex min-w-[3.5rem] justify-center rounded-full bg-raised px-2 py-0.5 font-mono text-[11px] font-semibold uppercase">
                  {formatDay(u.date)}
                </span>
                <span className={cn("h-1.5 w-1.5 shrink-0 rounded-full", KIND[u.kind].dot)} aria-hidden />
                <span className="min-w-0 flex-1 truncate text-[13px]">
                  {u.label}
                  <span className="sr-only"> ({KIND[u.kind].label})</span>
                </span>
                <span className="font-mono text-[13px] font-semibold tabular-nums">{formatWholeINR(u.amount_paise)}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </Panel>
  );
}
