import type { HistoryMonth } from "@/services/types";
import { LineChart } from "@/components/feature/LineChart";
import { MoneyCounter } from "@/components/feature/MoneyCounter";
import { formatINR } from "@/utils/money";
import { cn } from "@/utils/cn";
import { MONTHS } from "@/utils/dates";

/** "2026-09" -> "Sep '26". Parsed from the string so the viewer's timezone can't shift it. */
function monthLabel(ym: string): string {
  const [y, m] = ym.split("-").map(Number);
  return `${MONTHS[m - 1]} '${String(y).slice(2)}`;
}

/** One line of the breakdown: its colour dot and name on the left, the amount on the right. */
function Stat({ label, value, dot, tone }: { label: string; value: number; dot: string; tone?: "bad" }) {
  return (
    <div className="flex items-center justify-between gap-4 border-t border-separator px-5 py-3 md:px-6">
      <dt className="flex items-center gap-2 text-[14px]">
        <span aria-hidden className={cn("h-1.5 w-1.5 rounded-full", dot)} />
        {label}
      </dt>
      <dd className={cn("m-0 font-mono text-[14px] font-semibold tabular-nums", tone === "bad" && "text-over")}>
        {formatINR(value)}
      </dd>
    </div>
  );
}

/** Net worth this month, how it moved since last month, and the trend over time. */
export function NetWorthPanel({ months }: { months: HistoryMonth[] }) {
  return (
    <section aria-labelledby="worth-h" className="flex flex-col">
      <h2 id="worth-h" className="section-head">
        Net worth
      </h2>
      {months.length === 0 ? (
        <p className="empty-note m-0">Net worth history starts building as you update balances.</p>
      ) : (
        <NetWorthBody months={months} />
      )}
    </section>
  );
}

function NetWorthBody({ months }: { months: HistoryMonth[] }) {
  const current = months[months.length - 1];
  const previous = months.length > 1 ? months[months.length - 2] : null;
  const change = previous ? current.net_worth_paise - previous.net_worth_paise : null;

  return (
    <div className="flex flex-1 flex-col overflow-hidden rounded-2xl border border-separator bg-card">
      <div className="flex flex-col gap-5 p-5 md:p-6">
        <div>
          <p className="eyebrow m-0 mb-2 flex items-center gap-2">
            <span aria-hidden className="h-1.5 w-1.5 rounded-full bg-accent-red" />
            This month
          </p>
          <p className="m-0 font-metric text-[36px] font-semibold leading-none tracking-tight md:text-[44px]">
            <MoneyCounter paise={current.net_worth_paise} />
          </p>
          <p
            className={cn(
              "m-0 mt-2 text-[13px] tabular-nums",
              change === null ? "text-muted-foreground" : change >= 0 ? "text-good" : "text-over",
            )}
          >
            {change === null
              ? "First month tracked"
              : `${change >= 0 ? "Up" : "Down"} ${formatINR(Math.abs(change))} since last month`}
          </p>
        </div>
        {months.length > 1 && (
          <LineChart
            ariaLabel="Net worth over time"
            labels={months.map((m) => monthLabel(m.month))}
            series={[
              {
                label: "Net worth",
                values: months.map((m) => m.net_worth_paise),
                stroke: "stroke-accent-red",
                area: "hsl(var(--accent-red))",
              },
            ]}
          />
        )}
      </div>
      <Split liquid={current.liquid_paise} locked={current.locked_paise} debt={current.card_debt_paise} />
      <dl className="m-0 mt-auto">
        <Stat label="Cash and savings" value={current.liquid_paise} dot="bg-accent-emerald" />
        <Stat label="Locked in FDs and RDs" value={current.locked_paise} dot="bg-accent-blue" />
        <Stat
          dot="bg-accent-red"
          label="Card debt"
          value={current.card_debt_paise}
          tone={current.card_debt_paise > 0 ? "bad" : undefined}
        />
      </dl>
    </div>
  );
}

/** What the net worth is made of, as one bar with a 2px gap between parts. */
function Split({ liquid, locked, debt }: { liquid: number; locked: number; debt: number }) {
  const parts = [
    { v: Math.max(0, liquid), c: "bg-accent-emerald" },
    { v: Math.max(0, locked), c: "bg-accent-blue" },
    { v: Math.max(0, debt), c: "bg-accent-red" },
  ].filter((p) => p.v > 0);
  const total = parts.reduce((t, p) => t + p.v, 0);
  if (total <= 0) return null;
  return (
    <div aria-hidden className="mx-5 mb-5 flex h-2 gap-[2px] overflow-hidden rounded-full md:mx-6">
      {parts.map((p) => (
        <span key={p.c} className={cn("h-full transition-[flex-grow] duration-700", p.c)} style={{ flexGrow: p.v }} />
      ))}
    </div>
  );
}
