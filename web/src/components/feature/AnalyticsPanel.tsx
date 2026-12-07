import { useState, type ReactNode } from "react";
import { Link } from "react-router-dom";

import { Button } from "@/components/ui/button";
import { pillClass } from "@/components/ui/panel";
import { ACCENT, ACCENT_VAR, type Accent } from "@/components/ui/accent";
import {
  useAnalytics,
  type AnalyticsMonth,
  type AnalyticsOut,
  type AnalyticsPayee,
  type AnalyticsSalary,
} from "@/services/analytics";
import { formatDay, formatYearMonth as monthYear, monthShort, ordinal } from "@/utils/dates";
import { formatCompactINR, formatWholeINR } from "@/utils/money";
import { cn } from "@/utils/cn";

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** Whole rupees everywhere in this panel: "₹1,234", never "₹1,234.00". */
const rupees = formatWholeINR;

/** "ASHA STORES" -> "Asha Stores". */
const titleCase = (s: string) => s.toLowerCase().replace(/\b\w/g, (c) => c.toUpperCase());

/** The usual salary days: a short list, or the span when there are many. */
function daysLabel(days: number[]): string {
  if (days.length === 0) return "—";
  if (days.length <= 4) return days.map(ordinal).join(", ");
  return `${ordinal(days[0])} to ${ordinal(days[days.length - 1])}`;
}

/** "Person" is a guess (shops take UPI on personal QR codes too), so only the confident kinds are named. */
const KIND_LABEL: Record<AnalyticsPayee["kind"], string | null> = {
  merchant: "Merchant",
  shop: "Regular shop",
  person: null,
};

/** The card every block of this panel sits in. */
function Card({ id, className, children }: { id: string; className?: string; children: ReactNode }) {
  return (
    <section
      aria-labelledby={id}
      className={cn("flex flex-col gap-4 rounded-card border border-separator bg-card p-4 md:p-6", className)}
    >
      {children}
    </section>
  );
}

/** A card's title row: the section title, and a quiet note on the right. */
function Head({ id, title, note }: { id: string; title: string; note?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-2">
      <h3 id={id} className="m-0 text-section-title text-foreground">
        {title}
      </h3>
      {note && <span className="text-label-sm text-muted-foreground">{note}</span>}
    </div>
  );
}

/** A small raised box: a label above, a figure below. */
function Box({ label, value, tone, className }: { label: string; value: string; tone?: "good"; className?: string }) {
  return (
    <div className={cn("rounded-input border border-separator bg-raised p-3", className)}>
      <dt className="text-label-sm text-muted-foreground">{label}</dt>
      <dd className={cn("m-0 mt-1 font-mono text-metric-md tabular-nums", tone === "good" ? "text-accent-emerald" : "text-foreground")}>
        {value}
      </dd>
    </div>
  );
}

// Money in is emerald, spending red, investing blue: the same meaning everywhere on Money.
const SERIES: { key: "income_paise" | "spend_paise" | "invested_paise"; label: string; accent: Accent }[] = [
  { key: "income_paise", label: "Money in", accent: "emerald" },
  { key: "spend_paise", label: "Spent", accent: "red" },
  { key: "invested_paise", label: "Invested", accent: "blue" },
];

const CHART = {
  wide: { W: 960, H: 220, left: 52, right: 20, top: 24, base: 185, label: 208, font: 11 },
  phone: { W: 340, H: 140, left: 34, right: 8, top: 12, base: 112, label: 130, font: 9 },
} as const;

/** Twelve months of money in, spent and invested: three lines over a dashed grid. */
function MonthlyChart({
  months,
  size,
  hover,
  setHover,
  className,
}: {
  months: AnalyticsMonth[];
  size: keyof typeof CHART;
  hover: number | null;
  setHover: (i: number | null) => void;
  className?: string;
}) {
  const g = CHART[size];
  const peak = Math.max(1, ...months.flatMap((m) => [m.income_paise, m.spend_paise, m.invested_paise]));
  const step = (g.W - g.left - g.right) / Math.max(1, months.length - 1);
  const x = (i: number) => g.left + (months.length === 1 ? (g.W - g.left - g.right) / 2 : i * step);
  const y = (v: number) => g.base - (Math.max(0, v) / peak) * (g.base - g.top);
  const grid = [1, 2 / 3, 1 / 3];
  const every = size === "phone" && months.length > 6 ? 2 : 1;

  return (
    <svg
      viewBox={`0 0 ${g.W} ${g.H}`}
      className={cn("w-full overflow-visible", className)}
      role="img"
      aria-label="Money in and out, last 12 months"
      onPointerLeave={() => setHover(null)}
    >
      {grid.map((f) => (
        <g key={f}>
          <line x1={g.left} x2={g.W - g.right} y1={y(peak * f)} y2={y(peak * f)} stroke="hsl(var(--separator))" strokeDasharray="4 4" />
          <text x="0" y={y(peak * f) + 4} fill="hsl(var(--muted-foreground))" fontSize={g.font} fontFamily="Geist Mono">
            {formatCompactINR(peak * f)}
          </text>
        </g>
      ))}
      <line x1={g.left} x2={g.W - g.right} y1={g.base} y2={g.base} stroke="hsl(var(--separator))" />
      {hover !== null && (
        <line x1={x(hover)} x2={x(hover)} y1={g.top} y2={g.base} stroke="hsl(var(--muted-foreground))" strokeDasharray="3 3" />
      )}
      {SERIES.map((s) => (
        <polyline
          key={s.key}
          fill="none"
          stroke={ACCENT_VAR[s.accent]}
          strokeWidth={size === "wide" ? 2.5 : 2}
          strokeLinecap="round"
          strokeLinejoin="round"
          points={months.map((m, i) => `${x(i)},${y(m[s.key])}`).join(" ")}
        />
      ))}
      {hover !== null &&
        SERIES.map((s) => (
          <circle
            key={s.key}
            cx={x(hover)}
            cy={y(months[hover][s.key])}
            r="4"
            fill={ACCENT_VAR[s.accent]}
            stroke="hsl(var(--card))"
            strokeWidth="2"
          />
        ))}
      {months.map((m, i) => (
        <g key={m.month} onPointerEnter={() => setHover(i)}>
          <title>{`${monthYear(m.month)}: in ${rupees(m.income_paise)}, spent ${rupees(m.spend_paise)}, invested ${rupees(m.invested_paise)}`}</title>
          <rect x={x(i) - step / 2} y={g.top} width={step} height={g.label - g.top} fill="transparent" />
          {(months.length - 1 - i) % every === 0 && (
            <text
              x={x(i)}
              y={g.label}
              textAnchor="middle"
              fill={hover === i ? "hsl(var(--foreground))" : "hsl(var(--muted-foreground))"}
              fontSize={g.font}
              fontFamily="Geist Mono"
            >
              {monthShort(m.month)}
            </text>
          )}
        </g>
      ))}
    </svg>
  );
}

function FlowCard({ data }: { data: AnalyticsOut }) {
  const [hover, setHover] = useState<number | null>(null);
  const bps = data.savings_rate_bps;
  const m = data.months;
  const shown = hover === null ? null : m[hover];
  const span = m.length ? `${monthShort(m[0].month)}–${monthShort(m[m.length - 1].month)}` : "";
  return (
    <Card id="analytics-flow">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h3 id="analytics-flow" className="m-0 text-section-title text-foreground">
            Money in and out
          </h3>
          <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">
            {bps === null ? (
              "Savings rate needs a full month of income."
            ) : (
              <>
                <span className="font-mono text-foreground">{Math.round(bps / 100)}%</span>{" "}
                of your income kept over the last three full months.
              </>
            )}
            {span && ` · ${span}`}
          </p>
        </div>
        <ul className="m-0 flex list-none flex-wrap items-center gap-4 p-0 text-label-sm text-foreground">
          {SERIES.map((s) => (
            <li key={s.key} className="inline-flex items-center gap-1.5">
              <span aria-hidden className={cn("h-2.5 w-2.5 rounded-pill", ACCENT[s.accent])} />
              {s.label}
            </li>
          ))}
        </ul>
      </div>
      {m.length > 0 && (
        <>
          <MonthlyChart months={m} size="wide" hover={hover} setHover={setHover} className="h-52 max-md:hidden" />
          <MonthlyChart months={m} size="phone" hover={hover} setHover={setHover} className="h-32 md:hidden" />
        </>
      )}
      <p className="m-0 min-h-5 font-mono text-label-sm tabular-nums text-muted-foreground" aria-live="polite">
        {shown
          ? `${monthYear(shown.month)} · in ${rupees(shown.income_paise)} · spent ${rupees(shown.spend_paise)} · invested ${rupees(shown.invested_paise)}`
          : data.coverage && `Based on statements from ${formatDay(data.coverage.first_date)} to ${formatDay(data.coverage.last_date)}`}
      </p>
    </Card>
  );
}

/** The category bars take these colours in turn: the biggest red, then blue, grey, emerald, ink. */
const CATEGORY_BAR = ["bg-accent-red", "bg-accent-blue", "bg-muted-foreground", "bg-accent-emerald", "bg-foreground", "bg-muted-foreground"];

function CategoriesCard({ data, className }: { data: AnalyticsOut; className?: string }) {
  // "Uncategorized" isn't a place money went: show it as a prompt, and the bars without it.
  const unsorted = data.categories.find((c) => c.category === "uncategorized");
  const categories = data.categories.filter((c) => c.category !== "uncategorized").slice(0, 6);
  return (
    <Card id="analytics-categories" className={cn("justify-between gap-5", className)}>
      <div className="flex flex-col gap-2">
        <Head id="analytics-categories" title="Where the money goes" note="Last 90 days" />
        {unsorted && (
          <div className="flex items-center justify-between gap-3 rounded-input border border-separator bg-raised p-3.5">
            <p className="m-0 text-body-sm text-foreground">
              {`${rupees(unsorted.paise)} across ${plural(unsorted.count, "payment")} (${Math.round(unsorted.share_bps / 100)}%) isn't categorised yet.`}
            </p>
            <Link to="/spending" className={pillClass}>
              Categorise
            </Link>
          </div>
        )}
      </div>
      <ul className="m-0 flex list-none flex-col gap-3 p-0">
        {categories.map((c, i) => (
          <li key={c.category} className="flex flex-col gap-1">
            <div className="flex items-center justify-between gap-3 text-body-sm">
              <span className="font-semibold uppercase tracking-wider text-foreground">{c.category}</span>
              <span className="shrink-0 font-mono tabular-nums text-foreground">
                {`${rupees(c.paise)} · ${Math.round(c.share_bps / 100)}%`}
              </span>
            </div>
            <div aria-hidden className="h-2 overflow-hidden rounded-pill bg-raised">
              <div
                className={cn("h-full rounded-pill transition-[width] duration-180 ease-state", CATEGORY_BAR[i])}
                style={{ width: `${c.share_bps / 100}%` }}
              />
            </div>
          </li>
        ))}
      </ul>
    </Card>
  );
}

function PayeeRow({ p }: { p: AnalyticsPayee }) {
  const kind = KIND_LABEL[p.kind];
  return (
    <li className="flex items-center justify-between gap-4 py-2.5">
      <div className="min-w-0">
        <p className="m-0 truncate text-label-md text-foreground" title={titleCase(p.name)}>
          <span>{titleCase(p.name)}</span>
          {kind && (
            <span className="text-body-sm font-normal text-muted-foreground">
              {" · "}
              <span>{kind}</span>
            </span>
          )}
        </p>
        <p className="m-0 text-body-sm text-muted-foreground">{plural(p.count, "payment")}</p>
      </div>
      <span className="shrink-0 font-mono text-metric-md tabular-nums text-foreground">{rupees(p.paise)}</span>
    </li>
  );
}

function PayeesCard({ payees, className }: { payees: AnalyticsPayee[]; className?: string }) {
  const [all, setAll] = useState(false);
  const shown = all ? payees : payees.slice(0, 7);
  const rest = payees.slice(7);
  return (
    <Card id="analytics-payees" className={cn("justify-between", className)}>
      <Head id="analytics-payees" title="Top payees" note={`Last 90 days · Top ${payees.length}`} />
      <ul className="m-0 flex-1 list-none divide-y divide-separator p-0">
        {shown.map((p) => (
          <PayeeRow key={p.name} p={p} />
        ))}
      </ul>
      {rest.length > 0 && (
        <div className="flex items-center justify-between gap-3 border-t border-separator pt-2 text-body-sm text-muted-foreground">
          <span className="min-w-0">
            {all ? "" : `Also: ${rest.slice(0, 3).map((p) => `${titleCase(p.name)} (${rupees(p.paise)})`).join(", ")}`}
          </span>
          <button
            type="button"
            onClick={() => setAll((v) => !v)}
            className="shrink-0 text-label-sm text-foreground hover:underline"
          >
            {all ? "Show fewer" : `Show all ${payees.length}`}
          </button>
        </div>
      )}
    </Card>
  );
}

function SalaryCard({ salary, data }: { salary: AnalyticsSalary | null; data: AnalyticsOut }) {
  const { own_transfers: own, small_ticket: small } = data;
  const hasSmall = small.per_month_paise > 0 || own !== null;
  return (
    <Card id="analytics-salary" className="justify-between">
      <div>
        <h3 id="analytics-salary" className="m-0 text-section-title text-foreground">
          {salary ? "Salary & regular patterns" : "Regular patterns"}
        </h3>
        {salary && (
          <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">
            Usually arrives {salary.usual || daysLabel(salary.typical_days)}
          </p>
        )}
      </div>
      {salary && (
        <>
          <dl className="m-0 grid grid-cols-3 gap-3">
            <Box label="Average" value={rupees(salary.avg_paise)} />
            <Box label={`Last · ${formatDay(salary.last_on)}`} value={rupees(salary.last_paise)} tone="good" />
            <Box label="Next" value={formatDay(salary.next_expected)} />
          </dl>
          <p className="m-0 text-body-sm text-muted-foreground">
            {salary.missing_months.length > 0
              ? `No salary in ${salary.missing_months.map(monthYear).join(", ")}.`
              : "Every month in your statements has a salary."}
          </p>
        </>
      )}
      {hasSmall && (
        <section aria-labelledby="analytics-small" className="rounded-input border border-separator bg-raised p-3.5">
          <h4 id="analytics-small" className="m-0 text-label-sm font-normal text-muted-foreground">
            Small payments and transfers
          </h4>
          {small.per_month_paise > 0 && (
            <p className="m-0 mt-1 text-body-sm text-foreground">
              {`${rupees(small.per_month_paise)} a month goes on ${plural(small.per_month_count, "payment")} under ${rupees(small.threshold_paise)}.`}
            </p>
          )}
          {own && (
            <p className="m-0 mt-1 text-body-sm text-foreground">
              {`${plural(own.count, "transfer")} to and from your own accounts: ${rupees(own.out_paise)} out, ${rupees(own.in_paise)} in.`}
            </p>
          )}
        </section>
      )}
    </Card>
  );
}

/** The busiest day red, the next two blue and emerald, the rest a quiet grey. */
const WEEKDAY_RANK = ["bg-accent-red", "bg-accent-blue", "bg-accent-emerald"];

function WeekdayCard({ values }: { values: number[] }) {
  const peak = Math.max(1, ...values);
  const rank = [...values.keys()].filter((i) => values[i] > 0).sort((a, b) => values[b] - values[a]);
  return (
    <Card id="analytics-weekday" className="justify-between">
      <div>
        <h3 id="analytics-weekday" className="m-0 text-section-title text-foreground">
          Weekday spending
        </h3>
        <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">Relative rhythm Mon–Sun · last 90 days</p>
      </div>
      <div role="img" aria-label="Spending by weekday, last 90 days" className="grid h-32 grid-cols-7 items-end gap-2 pt-2">
        {values.map((v, i) => {
          const r = rank.indexOf(i);
          const color = r >= 0 && r < WEEKDAY_RANK.length ? WEEKDAY_RANK[r] : null;
          return (
            <div key={WEEKDAYS[i]} title={`${WEEKDAYS[i]}: ${rupees(v)}`} className="flex h-full flex-col items-center justify-end gap-1.5">
              <div
                className={cn("w-full rounded-t transition-[height] duration-180 ease-state", color ?? "bg-muted-foreground/50")}
                style={{ height: `${Math.max(2, (v / peak) * 100)}%` }}
              />
              <span className={cn("font-mono text-label-sm", color ? "text-foreground" : "text-muted-foreground")}>{WEEKDAYS[i]}</span>
            </div>
          );
        })}
      </div>
    </Card>
  );
}

function SipsCard({ sips }: { sips: AnalyticsOut["sips"] }) {
  const monthly = sips.reduce((a, s) => a + s.amount_paise, 0);
  return (
    <Card id="analytics-sips">
      <Head id="analytics-sips" title="SIPs" note={<span className="font-mono text-foreground">{`${rupees(monthly)} a month`}</span>} />
      <ul className="m-0 list-none divide-y divide-separator p-0">
        {sips.map((s, i) => (
          <li key={`${s.amount_paise}-${i}`} className="flex items-center justify-between gap-4 py-2.5">
            <div className="min-w-0">
              <p className="m-0 text-label-md text-foreground">{s.label}</p>
              <p className="m-0 text-body-sm text-muted-foreground">
                {`debits around the ${ordinal(s.usual_day)} · ${plural(s.months_seen, "month")}`}
              </p>
            </div>
            <span className="shrink-0 font-mono text-label-sm text-muted-foreground">{`last ${formatDay(s.last_on)}`}</span>
          </li>
        ))}
      </ul>
    </Card>
  );
}

function AutopayCard({ autopay }: { autopay: AnalyticsOut["autopay"] }) {
  return (
    <Card id="analytics-autopay">
      <Head id="analytics-autopay" title="AutoPay" note={plural(autopay.length, "mandate")} />
      <ul className="m-0 list-none divide-y divide-separator p-0">
        {autopay.map((a) => (
          <li key={a.name} className="flex items-center justify-between gap-4 py-2.5">
            <div className="min-w-0">
              <p className="m-0 truncate text-label-md text-foreground" title={titleCase(a.name)}>
                {titleCase(a.name)}
              </p>
              <p className="m-0 text-body-sm text-muted-foreground">{`${plural(a.count, "payment")} · last ${formatDay(a.last_on)}`}</p>
            </div>
            <span className="shrink-0 font-mono text-metric-md tabular-nums text-foreground">{rupees(a.amount_paise)}</span>
          </li>
        ))}
      </ul>
    </Card>
  );
}

/** The panel's main content, once there is statement coverage. */
function AnalyticsBody({ data }: { data: AnalyticsOut }) {
  const hasCategories = data.categories.length > 0;
  const hasPayees = data.top_payees.length > 0;
  const hasWeekdays = data.weekday_spend_paise.some((v) => v > 0);
  const hasSmall = data.small_ticket.per_month_paise > 0 || data.own_transfers !== null;
  const patterns: ReactNode[] = [];
  if (data.salary || hasSmall) patterns.push(<SalaryCard key="salary" salary={data.salary} data={data} />);
  if (hasWeekdays) patterns.push(<WeekdayCard key="weekday" values={data.weekday_spend_paise} />);
  if (data.notes.length > 0)
    patterns.push(
      <Card key="notes" id="analytics-notes" className="gap-3">
        <h3 id="analytics-notes" className="m-0 text-section-title text-foreground">
          Notes
        </h3>
        <ul className="m-0 flex list-disc flex-col gap-2 pl-4 text-body-sm text-muted-foreground">
          {data.notes.map((n) => (
            <li key={n}>{n}</li>
          ))}
        </ul>
      </Card>,
    );
  if (data.sips.length > 0) patterns.push(<SipsCard key="sips" sips={data.sips} />);
  if (data.autopay.length > 0) patterns.push(<AutopayCard key="autopay" autopay={data.autopay} />);

  return (
    <>
      <FlowCard data={data} />
      {(hasCategories || hasPayees) && (
        <div className="grid grid-cols-12 items-stretch gap-4 md:gap-6">
          {hasCategories && (
            <CategoriesCard data={data} className={hasPayees ? "col-span-12 lg:col-span-5" : "col-span-12"} />
          )}
          {hasPayees && (
            <PayeesCard payees={data.top_payees} className={hasCategories ? "col-span-12 lg:col-span-7" : "col-span-12"} />
          )}
        </div>
      )}
      {patterns.length > 0 && (
        <div aria-label="More money patterns" role="group" className="grid items-stretch gap-4 md:gap-6 lg:grid-cols-3">
          {patterns}
        </div>
      )}
    </>
  );
}

/** "Your money, from your statements": the flow, categories, payees and patterns. Needs statement coverage. */
export function AnalyticsPanel() {
  const { data, isLoading, isError, refetch } = useAnalytics();

  if (isLoading) {
    return <div className="h-64 animate-pulse rounded-card border border-separator bg-card" aria-label="Loading your money" />;
  }
  if (isError || !data) {
    return (
      <div className="rounded-card border border-separator bg-card p-5 text-center text-body-sm text-muted-foreground">
        Couldn't load this.{" "}
        <Button variant="link" className="h-auto p-0" onClick={() => refetch()}>
          Try again
        </Button>
      </div>
    );
  }

  return (
    <section aria-labelledby="analytics-title" className="flex flex-col gap-4 md:gap-6">
      <h2 id="analytics-title" className="sr-only">
        Your money, from your statements
      </h2>
      {data.coverage ? (
        <AnalyticsBody data={data} />
      ) : (
        <div className="flex flex-col items-start gap-4 rounded-card border border-separator bg-card p-4 md:p-6">
          <h3 className="m-0 text-section-title text-foreground">Money in and out</h3>
          <p className="m-0 text-body-sm text-muted-foreground">
            Upload a bank statement on Spending and this fills in: where the money goes, month by month.
          </p>
          <Link to="/spending" className={pillClass}>
            Go to Spending
          </Link>
        </div>
      )}
    </section>
  );
}
