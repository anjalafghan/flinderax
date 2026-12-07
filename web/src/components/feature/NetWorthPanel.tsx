import type { DashboardSummary, HistoryMonth } from "@/services/types";
import { Chip } from "@/components/ui/panel";
import { formatINR } from "@/utils/money";
import { cn } from "@/utils/cn";

const eyebrow = "m-0 text-label-sm uppercase tracking-wider text-muted-foreground";

/** One box of the breakdown: its name above, the amount below. */
function Part({ label, value, bad }: { label: string; value: number; bad?: boolean }) {
  return (
    <div className="rounded-input border border-separator bg-raised p-4">
      <dt className="text-label-sm text-muted-foreground">{label}</dt>
      <dd className={cn("m-0 mt-1 font-metric text-metric-xl tabular-nums", bad ? "text-accent-red" : "text-foreground")}>
        {formatINR(value)}
      </dd>
    </div>
  );
}

/** Net worth this month, struck beside last month's, how it moved, and what it is made of. */
export function NetWorthPanel({ months, className }: { months: HistoryMonth[]; className?: string }) {
  const current = months.at(-1);
  const previous = months.length > 1 ? months[months.length - 2] : null;
  const change = current && previous ? current.net_worth_paise - previous.net_worth_paise : null;

  return (
    <section
      aria-labelledby="worth-h"
      className={cn("flex flex-col justify-between gap-4 rounded-card border border-separator bg-card p-4 md:p-6", className)}
    >
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <h2 id="worth-h" className={eyebrow}>
            Net worth
          </h2>
          {current ? (
            <>
              <div className="mt-1 flex flex-wrap items-baseline gap-x-3">
                <p className="m-0 font-mono text-hero-title tabular-nums text-foreground max-md:text-section-title">
                  {formatINR(current.net_worth_paise)}
                </p>
                {previous && (
                  <s className="font-mono text-body-sm tabular-nums text-muted-foreground">
                    {formatINR(previous.net_worth_paise)}
                  </s>
                )}
              </div>
              <p
                className={cn(
                  "m-0 mt-1 text-body-sm",
                  change === null ? "text-muted-foreground" : change >= 0 ? "text-accent-emerald" : "text-accent-red",
                )}
              >
                {change === null
                  ? "First month tracked"
                  : `${change >= 0 ? "Up" : "Down"} ${formatINR(Math.abs(change))} since last month`}
              </p>
            </>
          ) : (
            <p className="m-0 mt-2 text-body-sm text-muted-foreground">
              Net worth history starts building as you update balances.
            </p>
          )}
        </div>
        {months.length > 0 && <Chip shade="raised">{`${months.length} ${months.length === 1 ? "month" : "months"} tracked`}</Chip>}
      </div>
      {current && (
        <dl className="m-0 grid gap-3 border-t border-separator pt-4 sm:grid-cols-3 md:gap-4">
          <Part label="Cash and savings" value={current.liquid_paise} />
          <Part label="Locked in FDs and RDs" value={current.locked_paise} />
          <Part label="Card debt" value={current.card_debt_paise} bad={current.card_debt_paise > 0} />
        </dl>
      )}
    </section>
  );
}

/**
 * This pay period's savings move, once it is made: the amount, "Save · Done", and the buckets it
 * went into (the yearly bills, the wants set aside, and what is kept as savings).
 */
export function SavedPanel({ summary, className }: { summary: DashboardSummary; className?: string }) {
  const step = summary.order.find((s) => s.key === "save");
  if (!step || step.status !== "done") return null;
  const b = summary.budget;
  const rest = Math.max(0, step.amount_paise - b.reserve_needs_paise - b.wants_set_aside_paise);
  const rows = [
    { label: "Yearly bills", paise: b.reserve_needs_paise },
    { label: "Wants set aside", paise: b.wants_set_aside_paise },
    { label: "Kept as savings", paise: rest, good: true },
  ].filter((r) => r.paise > 0);
  const account = summary.pots.reserve.account_name;
  return (
    <section
      aria-labelledby="saved-h"
      className={cn("flex flex-col justify-between gap-4 rounded-card border border-separator bg-card p-4 md:p-6", className)}
    >
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 id="saved-h" className={eyebrow}>
            Saved this pay period
          </h2>
          <p className="m-0 mt-1 font-mono text-hero-title tabular-nums text-foreground max-md:text-section-title">
            {formatINR(step.amount_paise)}
          </p>
        </div>
        <span className="inline-flex shrink-0 items-center gap-1.5 rounded-pill border border-separator bg-raised px-3 py-1 text-label-sm text-accent-emerald">
          <span aria-hidden className="h-1.5 w-1.5 rounded-pill bg-accent-emerald" />
          Save · Done
        </span>
      </div>
      <p className="m-0 text-body-sm text-muted-foreground">
        {rows.length > 1
          ? `Moved to ${account ?? "the reserve"} across ${rows.length === 2 ? "two" : "three"} buckets this pay period:`
          : step.detail}
      </p>
      {rows.length > 1 && (
        <dl className="m-0 flex flex-col gap-2.5 border-t border-separator pt-3">
          {rows.map((r) => (
            <div key={r.label} className="flex items-center justify-between text-body-sm">
              <dt className="text-muted-foreground">{r.label}</dt>
              <dd className={cn("m-0 font-mono text-metric-md tabular-nums", r.good ? "text-accent-emerald" : "text-foreground")}>
                {formatINR(r.paise)}
              </dd>
            </div>
          ))}
        </dl>
      )}
    </section>
  );
}
