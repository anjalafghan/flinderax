import { Clock } from "lucide-react";
import { Link, useNavigate } from "react-router-dom";

import { RollingRupees } from "@/components/ui/rolling";

import type { DashboardSummary, Status } from "@/services/types";
import { formatDay } from "@/utils/dates";
import { formatINR, formatWholeINR } from "@/utils/money";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { cn } from "@/utils/cn";
import { useCountUp } from "@/hooks/useCountUp";
import { buttonClass } from "@/components/ui/button-class";
import { Ring } from "@/components/ui/ring";
import { LightRays } from "@/components/ui/light-rays";
import { PulsatingButton } from "@/components/ui/pulsating-button";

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

/** The pay period as a row of days: gone ones filled, today in the tint, the rest still to come. */
function PeriodStrip({ start, until, today }: { start: string; until: string; today: string }) {
  const total = Math.max(1, Math.min(62, daysBetween(start, until)));
  const elapsed = Math.max(0, Math.min(total - 1, daysBetween(start, today)));
  return (
    <div className="flex flex-col gap-2">
      {/* Phones: one bar. Wider screens: a dot for every day. */}
      <div role="img" aria-label={`Day ${elapsed + 1} of ${total} in this pay period`}>
      <div className="h-1.5 overflow-hidden rounded-full bg-fill sm:hidden">
        <div className="h-full rounded-full bg-tint" style={{ width: `${((elapsed + 1) / total) * 100}%` }} />
      </div>
      <div
        className="hidden gap-[3px] sm:grid"
        style={{ gridTemplateColumns: `repeat(${total}, minmax(0, 1fr))` }}
      >
        {Array.from({ length: total }, (_, i) => (
          <span
            key={i}
            className={cn(
              "h-1.5 rounded-full",
              i < elapsed && "bg-foreground/25",
              i === elapsed && "bg-tint",
              i > elapsed && "bg-fill",
            )}
          />
        ))}
      </div>
      </div>
      <div className="flex justify-between text-[13px] text-muted-foreground">
        <span>{formatDay(start)}</span>
        <span className="hidden font-medium text-tint sm:inline">Today, {formatDay(today)}</span>
        <span>{formatDay(until)}</span>
      </div>
    </div>
  );
}

/** The ring's colour follows the pay period's pace, never alarm red. */
const RING: Record<Status, string> = {
  green: "hsl(var(--tint))",
  yellow: "hsl(var(--wheat))",
  red: "hsl(var(--warn))",
};

/** The light falling on the number takes the pace's colour, softly. */
const RAYS: Record<Status, string> = {
  green: "hsl(var(--tint) / 0.6)",
  yellow: "hsl(var(--wheat) / 0.5)",
  red: "hsl(var(--warn) / 0.4)",
};

/** The one number: what is safe to spend from now until the next payday. */
export function SafeToSpendHero({ summary }: { summary: DashboardSummary }) {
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
  const total = Math.max(1, daysBetween(summary.period_start, summary.until));
  const ringValue =
    summary.spending.tracked && summary.spending.allowance_paise > 0
      ? (Math.max(0, summary.spending.left_paise) / summary.spending.allowance_paise) * 100
      : (summary.days_left / total) * 100;
  const ringLabel =
    summary.spending.tracked && summary.spending.allowance_paise > 0
      ? `${formatWholeINR(Math.max(0, summary.spending.left_paise))} of the ${formatWholeINR(summary.spending.allowance_paise)} allowance left`
      : `${summary.days_left} of ${total} days left`;

  return (
    <section
      aria-labelledby="safe-title"
      data-status={summary.status}
      className="glass relative isolate flex flex-col gap-6 overflow-hidden rounded-2xl p-5 sm:p-7"
    >
      {/* Magic UI's rays blend with "screen", which vanishes on a light card; normal blending shows in both themes. */}
      <LightRays
        color={RAYS[summary.status]}
        count={freshness === "fresh" ? 7 : 4}
        length="120%"
        blur={32}
        className="-z-10 [&_*]:mix-blend-normal"
      />
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 id="safe-title" className="headline m-0">
          Safe to spend until {until}
        </h2>
        <span className="tone-quiet inline-flex min-h-7 items-center gap-1.5 rounded-full px-3 text-[13px] font-medium">
          <span aria-hidden className="h-1.5 w-1.5 rounded-full" style={{ background: RING[summary.status] }} />
          {pillLabel}
        </span>
      </div>

      <div className="flex flex-col gap-4 sm:flex-row sm:items-center sm:gap-8">
        <span className="hidden sm:block">
        <Ring
          value={ringValue}
          size={148}
          color={RING[summary.status]}
          label={ringLabel}
        >
          <span className="flex flex-col items-center leading-none">
            <span className="font-rounded text-[34px]">{summary.days_left}</span>
            <span className="mt-1 text-[13px] font-medium text-muted-foreground">
              {summary.days_left === 1 ? "day left" : "days left"}
            </span>
          </span>
        </Ring>
        </span>
        <div className="flex min-w-0 flex-col gap-2.5">
          <div className="flex items-center gap-4">
          {/* Phones: a small ring of days left beside the number, so the hero fits above the fold. */}
          <span className="sm:hidden">
            <Ring value={ringValue} size={60} color={RING[summary.status]} label={ringLabel}>
              <span className="font-rounded text-[17px] leading-none">{summary.days_left}d</span>
            </Ring>
          </span>
          <p
            aria-label={aria}
            className={cn(
              "m-0 font-rounded text-[44px] leading-none tracking-[-0.03em] sm:text-[64px] lg:text-[72px]",
              freshness === "fresh" && "text-foreground",
              freshness !== "fresh" && "text-foreground/70",
            )}
          >
            <MoneyCounter paise={wholeSafe} prefix={tilde} />
          </p>
          </div>
          <p className="m-0 max-w-[52ch] text-[17px] leading-[22px] text-muted-foreground md:text-[15px] md:leading-5">
            About{" "}
            <span className="font-semibold text-foreground">
              {tilde}
              {rupees(shownWeek)} a week
            </span>{" "}
            for the next {summary.days_left}{" "}
            {summary.days_left === 1 ? "day" : "days"}. {line}
          </p>
          {summary.short_by_paise > 0 && (
            <p className="m-0 text-[15px] text-muted-foreground md:text-[13px]">
              {summary.pots.spending.account_name ?? "Your spending account"} is
              short by {formatINR(summary.short_by_paise)} for the moves below.
              Mark what you’ve already dealt with, or skip this month’s savings
              top-up.
            </p>
          )}
          {summary.spending.tracked && summary.spending.overspend_paise > 0 && (
            <p className="m-0 text-[15px] text-muted-foreground md:text-[13px]">
              You’ve gone {formatINR(summary.spending.overspend_paise)} over this
              month’s spending allowance.
            </p>
          )}
        </div>
      </div>

      <PeriodStrip start={summary.period_start} until={summary.until} today={today} />

      {freshness !== "fresh" && oldest && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl bg-raised px-4 py-3">
          <div className="flex min-w-0 flex-[1_1_280px] items-start gap-3">
            <Clock className="mt-0.5 h-[18px] w-[18px] shrink-0 text-muted-foreground" strokeWidth={1.8} aria-hidden />
            {freshness === "stale" ? (
              <span className="flex flex-col gap-0.5">
                <span className="text-[15px] font-semibold">
                  This is a guess, based on {oldest.what} from {since}
                </span>
                <span className="text-[13px] text-muted-foreground">
                  {oldest.days_old} days old. Update it from your bank app and the
                  number becomes exact again.
                </span>
              </span>
            ) : (
              <span className="text-[15px] text-muted-foreground md:text-[13px]">
                {oldest.what} from {since} · {oldest.days_old} days old
              </span>
            )}
          </div>
          {freshness === "stale" ? (
            // The one pulsing control on Today: a guessed number is worth fixing first.
            <PulsatingButton
              type="button"
              onClick={() => navigate("/money")}
              pulseColor="hsl(var(--tint) / 0.45)"
              duration="1.8s"
              distance="10px"
              className={buttonClass({ size: "sm" })}
            >
              Update balance
            </PulsatingButton>
          ) : (
            <Link to="/money" className={buttonClass({ size: "sm" })}>
              Update
            </Link>
          )}
        </div>
      )}

      <div className="flex flex-wrap items-center justify-between gap-3 text-[15px] text-muted-foreground md:text-[13px]">
        <span>
          {summary.next_income
            ? `${summary.next_income.label} arrives ${formatDay(summary.next_income.arrives)} and isn’t counted here.`
            : summary.spending.tracked
              ? `${formatINR(summary.spending.spent_paise)} spent so far of a ${formatINR(summary.spending.allowance_paise)} allowance.`
              : "Spending isn’t tracked yet. Update a card from your bank app to start."}
        </span>
        <Link to="/working" className="font-medium text-tint no-underline hover:underline">
          See the working
        </Link>
      </div>
    </section>
  );
}
