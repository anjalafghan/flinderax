import type { ReactNode } from "react";
import { Wallet, Clock } from "lucide-react";
import { Link } from "react-router-dom";

import { Button } from "@/components/ui/button";
import {
  useInsights,
  type InsightRefund,
  type InsightsOut,
} from "@/services/insights";
import { formatDay, formatYearMonth as monthYear } from "@/utils/dates";
import { formatINR, formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";
import { Skeleton } from "@/components/ui/skeleton";
import { pillClass } from "@/components/ui/panel";

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** Whole rupees for the sentences: "₹1,234", not "₹1,234.00". */
const rupees = formatWholeINR;

const RAIL_LABEL: Record<InsightRefund["rail"], string> = {
  p2p: "to a person",
  p2m: "to a merchant",
  unknown: "UPI payment",
};

const IMPACT_TONE: Record<InsightsOut["health"]["actions"][number]["impact"], string> = {
  high: "border-accent-red text-accent-red",
  medium: "border-separator text-muted-foreground",
  low: "border-separator text-muted-foreground",
};

/** Score bands from the spec: 75+ good, 50 to 74 warn, under 50 over. */
function healthTone(score: number): "good" | "warn" | "over" {
  if (score >= 75) return "good";
  if (score >= 50) return "warn";
  return "over";
}

const HEALTH_LABEL = {
  good: "Healthy",
  warn: "Watch",
  over: "Needs attention",
} as const;

const HEALTH_TEXT = {
  good: "text-accent-emerald",
  warn: "text-accent-amber",
  over: "text-accent-red",
} as const;

/** No signal at all: nothing flagged and no health inputs. */
function isEmpty(d: InsightsOut): boolean {
  return (
    d.refunds.length === 0 &&
    d.charges.last_12m_paise === 0 &&
    d.duplicates.length === 0 &&
    d.unusual.length === 0 &&
    d.spend_to_payday === null &&
    d.health.savings_rate_bps === null &&
    d.health.emergency_months_tenths === null &&
    d.health.income_cv_bps === null
  );
}

/** A small pill beside a row: its outline says how much it matters. */
function Pill({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center whitespace-nowrap rounded-pill border bg-card px-2.5 py-0.5 text-label-sm",
        className ?? "border-separator text-muted-foreground",
      )}
    >
      {children}
    </span>
  );
}

/** One of the raised figure boxes beside the title: a label above, a figure below. */
function Figure({ label, value, unit, labelClass, valueClass }: { label: string; value: string; unit?: string; labelClass?: string; valueClass?: string }) {
  return (
    <div className="rounded-input border border-separator bg-raised px-4 py-2 text-center">
      <dt className={cn("text-label-sm", labelClass ?? "text-muted-foreground")}>{label}</dt>
      <dd className={cn("m-0 font-metric text-metric-xl tabular-nums", valueClass ?? "text-foreground")}>
        {value}
        {unit && <span className="text-body-sm text-muted-foreground">{unit}</span>}
      </dd>
    </div>
  );
}

/** A detail card below the health card: a title, a note on the right, and rows. */
function Detail({ id, title, note, children }: { id: string; title: string; note?: ReactNode; children: ReactNode }) {
  return (
    <section
      aria-labelledby={id}
      className="col-span-12 flex flex-col gap-3 rounded-card border border-separator bg-card p-4 md:p-6 lg:col-span-6"
    >
      <div className="flex items-center justify-between gap-3">
        <h3 id={id} className="m-0 text-card-title text-foreground">
          {title}
        </h3>
        {note && <span className="shrink-0 text-label-sm text-muted-foreground">{note}</span>}
      </div>
      {children}
    </section>
  );
}

function Row({ name, line, right }: { name: ReactNode; line?: ReactNode; right: ReactNode }) {
  return (
    <li className="flex items-center justify-between gap-4 py-2">
      <div className="min-w-0">
        <p className="m-0 truncate font-semibold text-foreground">{name}</p>
        {line && <p className="m-0 text-muted-foreground">{line}</p>}
      </div>
      <span className="shrink-0 font-mono tabular-nums text-foreground">{right}</span>
    </li>
  );
}

const rows = "m-0 list-none divide-y divide-separator p-0 text-body-sm";

function HealthCard({ data }: { data: InsightsOut }) {
  const health = data.health;
  const tone = healthTone(health.score);
  const p = data.spend_to_payday;
  const rate = health.savings_rate_bps;
  return (
    <div className="flex flex-col gap-5 rounded-card border border-separator bg-card p-4 md:p-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="min-w-0 flex-1 basis-72">
          <h2 className="m-0 text-section-title text-foreground">
            <span id="insights-title">Insights</span>
            <span className="text-muted-foreground"> · What your transactions say</span>
          </h2>
          <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">
            Health: <span className={HEALTH_TEXT[tone]}>{HEALTH_LABEL[tone]}</span>
            {p &&
              ` · Between ${rupees(p.p10_paise)} and ${rupees(p.p90_paise)} likely to go before payday in ${plural(p.days, "day")} (most likely ${rupees(p.p50_paise)}).`}
          </p>
        </div>
        <dl className="m-0 flex flex-wrap items-center gap-3 md:gap-4">
          <Figure label="Health" labelClass={HEALTH_TEXT[tone]} value={String(health.score)} unit="/100" />
          <Figure
            label="Savings rate"
            value={rate === null ? "—" : `${Math.round(rate / 100)}%`}
            valueClass={rate !== null && rate < 0 ? "text-accent-red" : undefined}
          />
          <Figure
            label="Emergency"
            value={health.emergency_months_tenths === null ? "—" : `${(health.emergency_months_tenths / 10).toFixed(1)} mo`}
          />
        </dl>
      </div>
      {health.actions.length > 0 && (
        <ol className="m-0 grid list-none gap-3 p-0 md:grid-cols-3 md:gap-4">
          {health.actions.map((a) => (
            <li key={a.text} className="flex flex-col justify-between gap-2 rounded-input border border-separator bg-raised p-4">
              <p className="m-0 text-body-sm text-foreground">{a.text}</p>
              <span className="self-start">
                <Pill className={IMPACT_TONE[a.impact]}>{a.impact} impact</Pill>
              </span>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}

function RefundsCard({ refunds }: { refunds: InsightRefund[] }) {
  return (
    <Detail id="insights-refunds" title="Failed UPI refunds owed" note={`${refunds.length} waiting`}>
      <p className="m-0 text-body-sm text-muted-foreground">
        RBI requires failed UPI debits to be reversed within a day (to a person) or five days (to a merchant);
        after that the bank owes ₹100 a day.
      </p>
      <ul className={rows}>
        {refunds.map((r) => (
          <li key={r.txn_id} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-2">
            <div className="min-w-0">
              <p className="m-0 truncate font-semibold text-foreground">{r.merchant ?? "Unknown payee"}</p>
              <p className="m-0 text-muted-foreground">
                {formatINR(r.amount_paise)} · {RAIL_LABEL[r.rail]} · debited {formatDay(r.occurred_on)}
              </p>
            </div>
            {r.status === "overdue" ? (
              <Pill className="border-accent-red text-accent-red">
                {plural(r.days_overdue, "day")} late · bank owes {rupees(r.compensation_paise)}
              </Pill>
            ) : (
              <Pill>Due {formatDay(r.due_by)}</Pill>
            )}
          </li>
        ))}
      </ul>
    </Detail>
  );
}

function ChargesCard({ charges }: { charges: InsightsOut["charges"] }) {
  return (
    <Detail
      id="insights-charges"
      title="Charges & fees"
      note={<span className="font-mono text-foreground">{formatINR(charges.last_12m_paise)}</span>}
    >
      <p className="m-0 text-body-sm text-muted-foreground">Bank charges and fees in the last 12 months.</p>
      <ul className={rows}>
        {charges.items.map((c) => (
          <Row key={c.label} name={c.label} line={c.count > 1 ? `×${c.count}` : undefined} right={formatINR(c.amount_paise)} />
        ))}
      </ul>
    </Detail>
  );
}

function DuplicatesCard({ duplicates }: { duplicates: InsightsOut["duplicates"] }) {
  return (
    <Detail id="insights-duplicates" title="Possible duplicate charges" note={`${duplicates.length} flagged`}>
      <ul className={rows}>
        {duplicates.map((d) => (
          <Row
            key={`${d.merchant}-${d.occurred_on}-${d.amount_paise}`}
            name={d.merchant}
            line={`${plural(d.count, "charge")} on ${formatDay(d.occurred_on)}`}
            right={formatINR(d.amount_paise)}
          />
        ))}
      </ul>
    </Detail>
  );
}

function UnusualCard({ unusual }: { unusual: InsightsOut["unusual"] }) {
  return (
    <Detail id="insights-unusual" title="Unusual months" note="vs usual monthly">
      <ul className={rows}>
        {unusual.map((u) => (
          <li key={`${u.category}-${u.month}`} className="flex items-center justify-between gap-4 py-2">
            <span className="text-foreground">{`${u.category} in ${monthYear(u.month)}`}</span>
            <span className="shrink-0 font-mono tabular-nums text-foreground">
              {rupees(u.amount_paise)} <span className="text-muted-foreground">vs {rupees(u.typical_paise)}</span>
            </span>
          </li>
        ))}
      </ul>
    </Detail>
  );
}

/** Insights: what the transactions say. The health card, then a card for each thing worth a look. */
export function InsightsPanel() {
  const { data, isLoading, isError, refetch } = useInsights();

  if (isLoading) {
    return <Skeleton className="h-64 rounded-card" label="Loading insights" />;
  }
  if (isError || !data) {
    return (
      <div className="rounded-card border border-separator bg-card p-5 text-center text-body-sm text-muted-foreground">
        Couldn't load your insights.{" "}
        <Button variant="link" className="h-auto p-0" onClick={() => refetch()}>
          Try again
        </Button>
      </div>
    );
  }

  if (isEmpty(data)) {
    return (
      <section
        id="insights"
        aria-labelledby="insights-title"
        className="flex flex-col gap-2 rounded-card border border-separator bg-card p-4 md:p-6"
      >
        <h2 className="m-0 text-section-title text-foreground">
          <span id="insights-title">Insights</span>
          <span className="text-muted-foreground"> · What your transactions say</span>
        </h2>
        <p className="m-0 text-body-sm text-muted-foreground">
          Not enough transactions yet. Import a statement or forward bank alerts to see insights.
        </p>
      </section>
    );
  }

  const details = data.refunds.length + (data.charges.last_12m_paise > 0 ? 1 : 0) + data.duplicates.length + data.unusual.length;
  return (
    <section id="insights" aria-labelledby="insights-title" className="flex flex-col gap-4 md:gap-6">
      <HealthCard data={data} />
      {details > 0 && (
        <div className="grid grid-cols-12 items-stretch gap-4 md:gap-6">
          {data.refunds.length > 0 && <RefundsCard refunds={data.refunds} />}
          {data.charges.last_12m_paise > 0 && <ChargesCard charges={data.charges} />}
          {data.duplicates.length > 0 && <DuplicatesCard duplicates={data.duplicates} />}
          {data.unusual.length > 0 && <UnusualCard unusual={data.unusual} />}
        </div>
      )}
    </section>
  );
}

/**
 * A one-line nudge for the dashboard: an overdue failed-UPI refund if there is one, otherwise the
 * spend-to-payday range. Renders nothing when there is neither (or while loading / on error).
 */
/** `refundsOnly`: Today shows the forecast in its own card, so only an overdue refund is said here. */
export function InsightsNudge({ refundsOnly = false }: { refundsOnly?: boolean }) {
  const { data } = useInsights();
  if (!data) return null;

  const overdue = data.refunds.filter((r) => r.status === "overdue");
  if (overdue.length > 0) {
    const owed = overdue.reduce((a, r) => a + r.compensation_paise, 0);
    return (
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-card border border-separator bg-card p-4 md:px-6">
        <span className="flex items-center gap-2.5 text-label-md">
          <Clock
            className="h-[18px] w-[18px] shrink-0 text-accent-red"
            strokeWidth={1.6}
            aria-hidden
          />
          {`${plural(overdue.length, "failed UPI refund")} overdue · bank owes ${rupees(owed)}`}
        </span>
        <Link to="/money#insights" className={pillClass}>
          See insights
        </Link>
      </div>
    );
  }

  const p = data.spend_to_payday;
  if (p && !refundsOnly) {
    return (
      <p className="m-0 flex flex-wrap items-center justify-between gap-3 rounded-card border border-separator bg-card p-4 text-body-sm md:px-6">
        <span className="flex items-center gap-2.5">
          <Wallet
            className="h-[18px] w-[18px] shrink-0"
            strokeWidth={1.6}
            aria-hidden
          />
          {`Between ${rupees(p.p10_paise)} and ${rupees(p.p90_paise)} likely to go before payday in ${plural(p.days, "day")}.`}
        </span>
        <Link to="/money#insights" className={pillClass}>
          Insights
        </Link>
      </p>
    );
  }
  return null;
}
