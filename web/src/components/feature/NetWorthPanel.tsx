import type { HistoryMonth } from "@/services/types";
import { LineChart } from "@/components/feature/LineChart";
import { MoneyCounter } from "@/components/feature/MoneyCounter";
import { formatINR } from "@/utils/money";
import { cn } from "@/utils/cn";

const MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

/** "2026-09" -> "Sep '26". Parsed from the string so the viewer's timezone can't shift it. */
function monthLabel(ym: string): string {
  const [y, m] = ym.split("-").map(Number);
  return `${MONTHS[m - 1]} '${String(y).slice(2)}`;
}

/** One line of the breakdown: what it is on the left, the amount on the right, as in Settings. */
function Stat({ label, value, tone }: { label: string; value: number; tone?: "bad" }) {
  return (
    <div className="ledger-row px-4 md:px-5">
      <dt className="text-[17px] md:text-[15px]">{label}</dt>
      <dd className={cn("m-0 font-rounded text-[17px] tabular-nums md:text-[15px]", tone === "bad" ? "text-over" : "text-muted-foreground")}>
        {formatINR(value)}
      </dd>
    </div>
  );
}

/** Net worth this month, how it moved since last month, and the trend over time. */
export function NetWorthPanel({ months }: { months: HistoryMonth[] }) {
  return (
    <section aria-labelledby="worth-h">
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
    <div className="glass overflow-hidden rounded-2xl">
      <div className="flex flex-col gap-5 p-5 md:p-6">
        <div>
          <p className="m-0 font-rounded text-[44px] font-semibold leading-none tracking-tight md:text-[56px]">
            <MoneyCounter paise={current.net_worth_paise} />
          </p>
          <p
            className={cn(
              "m-0 mt-2 text-[15px] tabular-nums",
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
                stroke: "stroke-tint",
                area: "hsl(var(--tint))",
              },
            ]}
          />
        )}
      </div>
      <dl className="m-0 shadow-[inset_0_0.5px_0_hsl(var(--separator))]">
        <Stat label="Cash and savings" value={current.liquid_paise} />
        <Stat label="Locked in FDs and RDs" value={current.locked_paise} />
        <Stat
          label="Card debt"
          value={current.card_debt_paise}
          tone={current.card_debt_paise > 0 ? "bad" : undefined}
        />
      </dl>
    </div>
  );
}
