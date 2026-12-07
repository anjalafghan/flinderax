import { CalendarHeart, Clock } from "lucide-react";
import { Link, useNavigate } from "react-router-dom";

import { RollingRupees } from "@/components/ui/rolling";

import type { DashboardSummary, Status } from "@/services/types";
import { formatDay } from "@/utils/dates";
import { formatINR, formatWholeINR } from "@/utils/money";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { cn } from "@/utils/cn";
import { useCountUp } from "@/hooks/useCountUp";
import { Ring } from "@/components/ui/ring";
import { Bar, PillLink, pillClass } from "@/components/ui/panel";

/** Rupees that roll into place once; reads exactly like formatINR (with the prefix, if any). */
export function MoneyCounter({
  paise,
  prefix,
  className,
}: {
  paise: number;
  prefix?: string;
  className?: string;
}) {
  return <RollingRupees paise={paise} prefix={prefix} className={className} />;
}

/** Balances this old or older make the number a guess, not just a little behind. */
const STALE_GUESS_DAYS = 21;

interface Tone {
  label: string;
  /** Shown instead of `label` when the data behind the number is old. */
  unsure: string;
  line: (until: string) => string;
}

const TONES: Record<Status, Tone> = {
  green: {
    label: "On a comfortable pace",
    unsure: "Likely on pace",
    line: () => "On track. Nicely done.",
  },
  yellow: {
    label: "A little snug",
    unsure: "Likely snug",
    line: () => "A little care this week keeps you comfortable.",
  },
  red: {
    label: "A bit over plan",
    unsure: "Possibly over plan",
    line: (u) => `Pause non-essentials until ${u}. You can get back on track.`,
  },
};

/** Whole rupees: the hero is a reading, not a ledger, so paise are dropped. */
const rupees = formatWholeINR;

/** "2026-11-08" minus `days` days, as an ISO date. */
function isoMinusDays(iso: string, days: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  const t = new Date(y, m - 1, d - days);
  return localIsoDate(t);
}

/** The pay period as one bar: gone days filled in the ink, with the dates under it. */
function PeriodStrip({ start, until, today }: { start: string; until: string; today: string }) {
  const total = Math.max(1, Math.min(62, daysBetween(start, until)));
  const elapsed = Math.max(0, Math.min(total - 1, daysBetween(start, today)));
  const pct = ((elapsed + 1) / total) * 100;
  return (
    <div className="flex flex-col gap-1.5">
      <div
        role="img"
        aria-label={`Day ${elapsed + 1} of ${total} in this pay period`}
        className="flex h-1.5 overflow-hidden rounded-pill bg-raised"
      >
        <div className="h-full rounded-pill bg-foreground" style={{ width: `${pct}%` }} />
      </div>
      <div className="flex items-center justify-between font-mono text-label-sm tabular-nums text-muted-foreground md:text-body-sm">
        <span>{formatDay(start)}</span>
        <span className="font-medium text-foreground">Today, {formatDay(today)}</span>
        <span>{formatDay(until)}</span>
      </div>
    </div>
  );
}

/** The ring's colour follows the pay period's pace, never alarm red. */
const RING: Record<Status, string> = {
  green: "hsl(var(--accent-blue))",
  yellow: "hsl(var(--accent-amber))",
  red: "hsl(var(--accent-amber))",
};

/** The status dot beside the pill: emerald on pace, amber snug, red over. */
const DOT: Record<Status, string> = {
  green: "bg-accent-emerald",
  yellow: "bg-accent-amber",
  red: "bg-accent-red",
};

/** The working's labels, cut to a word or two for the short version beside the number. */
function shortLabel(label: string): string {
  if (label.endsWith(" balance")) return `In ${label.slice(0, -" balance".length)}`;
  if (label.startsWith("Fixed payments")) return "Bills before payday";
  if (label.startsWith("Card bills")) return "Card bills";
  if (label.startsWith("Savings top-up")) return "Savings to move";
  if (label.startsWith("Held back to fit")) return "Over the allowance";
  return label;
}

/** The working in a few lines: the balance, then each amount taken off it. Totals stay on /working. */
function WorkingBrief({ lines, className }: { lines: DashboardSummary["breakdown"]; className?: string }) {
  const shown = lines.filter((l) => !l.total && l.amount_paise !== 0);
  if (!shown.length) return null;
  return (
    <dl
      className={cn(
        "m-0 grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 rounded-input border border-separator bg-card/85 px-3.5 py-2.5 text-body-sm md:min-w-[240px] md:gap-x-6 md:gap-y-1.5 md:px-4 md:py-3",
        className,
      )}
    >
      {shown.map((l, i) => (
        <div key={l.label} className="contents">
          <dt className="truncate text-muted-foreground">{shortLabel(l.label)}</dt>
          <dd className="m-0 text-right font-mono text-metric-md tabular-nums text-foreground">
            {i > 0 && l.amount_paise < 0 ? "− " : ""}
            {formatWholeINR(Math.abs(l.amount_paise))}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** What is left of each part, kept apart: personal spending and the Dates money. */
function Parts({ spending }: { spending: DashboardSummary["spending"] }) {
  const d = spending.dates;
  if (!d) return null;
  const parts = [
    { name: "Personal", left: spending.personal_left_paise, of: spending.personal_allowance_paise, accent: "blue" as const },
    { name: "Dates", left: d.left_paise, of: d.allowance_paise, accent: "emerald" as const },
  ];
  return (
    <dl className="m-0 grid grid-cols-2 gap-3 md:gap-4">
      {parts.map((p) => (
        <div key={p.name} className="flex flex-col gap-1.5 rounded-input border border-separator bg-card/90 p-3 md:gap-2 md:p-4">
          <div className="flex items-baseline justify-between gap-2">
            <dt className="text-label-sm text-muted-foreground">{p.name}</dt>
            <dd className={cn("m-0 font-mono text-metric-md tabular-nums text-foreground", p.left < 0 && "text-over")}>
              {p.left < 0 ? `${rupees(-p.left)} over` : rupees(p.left)}
            </dd>
          </div>
          <Bar pct={p.of > 0 ? (Math.max(0, p.left) / p.of) * 100 : 0} accent={p.accent} track="bg-canvas" />
          <dd className="m-0 text-body-sm tabular-nums text-muted-foreground">left of {rupees(p.of)}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Planned dates and set-aside goals: already spoken for, said beside the number, never taken off. */
function PlannedNote({ planned, safe }: { planned: DashboardSummary["planned"]; safe: number }) {
  if (!planned || planned.total_paise <= 0) return null;
  const names = planned.items.map((i) => i.label);
  const shown = names.length > 3 ? `${names.slice(0, 3).join(", ")} and ${names.length - 3} more` : names.join(", ");
  const over = planned.total_paise - safe;
  return (
    <div className="flex items-start gap-3 rounded-input border border-separator bg-card/90 px-4 py-3">
      <CalendarHeart className="mt-0.5 h-[18px] w-[18px] shrink-0 text-muted-foreground" strokeWidth={1.8} aria-hidden />
      <p className="m-0 text-body-sm text-muted-foreground">
        <span className="font-semibold text-foreground">{formatWholeINR(planned.total_paise)}</span> of this is
        already planned: {shown}.
        {over > 0 && (
          <span className="text-warn"> That’s {formatWholeINR(over)} more than is safe to spend now.</span>
        )}
      </p>
    </div>
  );
}

/** The one number: what is safe to spend from now until the next payday. */
export function SafeToSpendHero({
  summary,
  photo,
}: {
  summary: DashboardSummary;
  /** The latest kept-date photo, shown faint behind the figures. */
  photo?: { url: string; title: string } | null;
}) {
  const navigate = useNavigate();
  const today = localIsoDate();
  const until = formatDay(summary.until);
  const t = TONES[summary.status];

  // Freshness comes from the oldest stale input. Over a week: "~" and a softer number; three weeks: a guess.
  const oldest = summary.stale.reduce<DashboardSummary["stale"][number] | null>(
    (a, s) => (!a || s.days_old > a.days_old ? s : a),
    null,
  );
  const freshness: "fresh" | "week" | "stale" = !oldest
    ? "fresh"
    : oldest.days_old >= STALE_GUESS_DAYS
      ? "stale"
      : "week";
  const tilde = freshness === "fresh" ? "" : "~";
  const since = oldest ? formatDay(isoMinusDays(today, oldest.days_old)) : "";

  const pillLabel = freshness === "fresh" ? t.label : t.unsure;

  const line =
    freshness === "fresh"
      ? t.line(until)
      : freshness === "week"
        ? `Could be a little lower: spending since ${since} isn’t counted.`
        : `Could be lower: spending since ${since} isn’t counted.`;

  const shownWeek = useCountUp(summary.per_week_paise);
  const wholeSafe = Math.round(summary.safe_to_spend_paise / 100) * 100;
  const amount = rupees(summary.safe_to_spend_paise);
  const aria =
    freshness === "fresh"
      ? `Safe to spend: ${amount}`
      : `Safe to spend: roughly ${amount}, from a ${oldest!.days_old}-day-old balance`;

  // The ring: what is left of the spending allowance when spending is tracked, else the days left.
  // With Dates kept apart it is the personal part, like the number it sits beside.
  const total = Math.max(1, daysBetween(summary.period_start, summary.until));
  const sp = summary.spending;
  const [left, of] = sp.dates
    ? [sp.personal_left_paise, sp.personal_allowance_paise]
    : [sp.left_paise, sp.allowance_paise];
  const ringValue =
    sp.tracked && of > 0
      ? (Math.max(0, left) / of) * 100
      : (summary.days_left / total) * 100;
  const ringLabel =
    sp.tracked && of > 0
      ? `${formatWholeINR(Math.max(0, left))} of the ${formatWholeINR(of)} ${sp.dates ? "personal " : ""}allowance left`
      : `${summary.days_left} of ${total} days left`;

  return (
    <section
      aria-labelledby="safe-title"
      data-status={summary.status}
      className="relative isolate overflow-hidden rounded-card border border-separator bg-card p-5 sm:p-8"
    >
      <HeroBackdrop photo={photo} />

      <div className="relative z-10 flex flex-col gap-4 md:gap-6">
        {/* One grid, two arrangements: on a phone the ledger drops under the number. */}
        <div className="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-4 gap-y-4 [grid-template-areas:'title_title'_'ring_amount'_'brief_brief'_'parts_parts'] md:grid-cols-[auto_minmax(0,1fr)_auto] md:gap-x-10 md:gap-y-6 md:[grid-template-areas:'title_title_brief'_'ring_amount_amount'_'ring_parts_parts']">
          <div className="flex flex-col gap-1.5 self-start [grid-area:title] md:gap-2">
            <h2 id="safe-title" className="m-0 text-balance text-page-title text-foreground md:text-hero-title">
              Safe to spend until {until}
            </h2>
            <span className="inline-flex items-center gap-1.5 self-start rounded-pill border border-separator bg-card/90 px-2.5 py-1 text-label-sm text-foreground md:gap-2 md:px-3">
              <span aria-hidden className={cn("h-1.5 w-1.5 rounded-pill", DOT[summary.status])} />
              {pillLabel}
            </span>
          </div>
          <WorkingBrief lines={summary.breakdown} className="self-start [grid-area:brief]" />
          <Ring
            value={ringValue}
            color={RING[summary.status]}
            track="hsl(var(--separator))"
            label={ringLabel}
            className="h-24 w-24 rounded-pill bg-canvas/60 [grid-area:ring] md:h-36 md:w-36"
          >
            <span className="flex flex-col items-center">
              <span className="font-metric text-metric-xl tabular-nums text-foreground md:text-hero-title">{summary.days_left}</span>
              <span className="text-label-sm text-muted-foreground md:text-body-sm md:font-normal">
                {summary.days_left === 1 ? "day left" : "days left"}
              </span>
            </span>
          </Ring>
          <div className="min-w-0 [grid-area:amount] md:self-end">
            <p
              aria-label={aria}
              className={cn("m-0 font-metric text-hero-title tabular-nums text-foreground", freshness !== "fresh" && "text-foreground/70")}
            >
              <MoneyCounter paise={wholeSafe} prefix={tilde} />
            </p>
            <p className="m-0 mt-1 text-pretty text-body-sm text-muted-foreground md:text-body-md">
              About{" "}
              <span className="font-medium text-foreground">
                {tilde}
                {rupees(shownWeek)} a week
              </span>{" "}
              for the next {summary.days_left} {summary.days_left === 1 ? "day" : "days"}. {line}
            </p>
          </div>
          <div className="min-w-0 [grid-area:parts] md:self-start">
            <Parts spending={summary.spending} />
          </div>
        </div>

        {summary.short_by_paise > 0 && (
          <p className="m-0 text-body-sm text-muted-foreground">
            {summary.pots.spending.account_name ?? "Your spending account"} is
            short by {formatINR(summary.short_by_paise)} for the moves below.
            Mark what you’ve already dealt with, or skip this month’s savings
            top-up.
          </p>
        )}
        {summary.spending.tracked && summary.spending.overspend_paise > 0 && (
          <p className="m-0 text-body-sm text-muted-foreground">
            You’ve gone {formatINR(summary.spending.overspend_paise)} over this
            month’s spending allowance.
          </p>
        )}

        <PlannedNote planned={summary.planned} safe={summary.safe_to_spend_paise} />

        {freshness !== "fresh" && oldest && (
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-input border border-separator bg-card/90 px-4 py-3">
            <div className="flex min-w-0 flex-[1_1_280px] items-start gap-3">
              <Clock className="mt-0.5 h-[18px] w-[18px] shrink-0 text-accent-amber" strokeWidth={1.8} aria-hidden />
              {freshness === "stale" ? (
                <span className="flex flex-col gap-0.5">
                  <span className="text-label-md">
                    This is a guess, based on {oldest.what} from {since}
                  </span>
                  <span className="text-body-sm text-muted-foreground">
                    {oldest.days_old} days old. Update it from your bank app and the
                    number becomes exact again.
                  </span>
                </span>
              ) : (
                <span className="text-body-sm text-muted-foreground">
                  {oldest.what} from {since} · {oldest.days_old} days old
                </span>
              )}
            </div>
            {freshness === "stale" ? (
              <button type="button" onClick={() => navigate("/money")} className={pillClass}>
                Update balance
              </button>
            ) : (
              <Link to="/money" className={pillClass}>
                Update
              </Link>
            )}
          </div>
        )}

        <div className="flex flex-col gap-3 border-t border-separator pt-3 md:pt-4">
          <PeriodStrip start={summary.period_start} until={summary.until} today={today} />
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="m-0 text-body-sm text-muted-foreground">
              {summary.next_income
                ? `${summary.next_income.label} arrives ${formatDay(summary.next_income.arrives)} and isn’t counted here.`
                : summary.spending.tracked
                  ? `${formatINR(summary.spending.spent_paise)} spent so far of a ${formatINR(summary.spending.allowance_paise)} allowance.`
                  : "Spending isn’t tracked yet. Update a card from your bank app to start."}
            </p>
            <PillLink to="/working">See the working</PillLink>
          </div>
        </div>
      </div>
    </section>
  );
}

/**
 * Behind the hero: the couple's latest kept-date photo in greyscale under the canvas scrim, as in the
 * mockup. Without one, the hero is a plain card.
 */
function HeroBackdrop({ photo }: { photo?: { url: string; title: string } | null }) {
  if (!photo) return null;
  return (
    <div aria-hidden className="pointer-events-none absolute inset-0">
      <img src={photo.url} alt="" className="photo-mono h-full w-full object-cover object-[50%_46%]" />
      <div className="absolute inset-0 bg-gradient-to-b from-card/85 via-card/75 to-card/95 md:bg-gradient-to-r md:from-card/95 md:via-card/90 md:to-card/75 dark:from-canvas/85 dark:via-canvas/75 dark:to-canvas/95 dark:md:from-canvas/95 dark:md:via-canvas/75 dark:md:to-canvas/65" />
    </div>
  );
}
