import { ArrowRight } from "lucide-react";
import { Link } from "react-router-dom";

import type { Road, RoadArea, RoadSource } from "@/services/road";
import { formatWholeINR } from "@/utils/money";
import { byYear, monthShort } from "./glance";

// Money sky, family rose, cover mint: the party colours, so the road reads at a glance.
const AREA_COLOR: Record<RoadArea, string> = {
  money: "hsl(var(--c-sky))",
  family: "hsl(var(--c-rose))",
  health: "hsl(var(--c-mint))",
};

const AREA_NAME: Record<RoadArea, string> = {
  money: "Money",
  family: "Family",
  health: "Cover",
};

const SOURCE_NAME: Record<RoadSource, string> = {
  life: "Life plan",
  goal: "Savings goal",
  payment: "Year ahead",
  cover: "Missing cover",
};

/** Whole rupees for planning figures. */
const rupees = formatWholeINR;

/**
 * The road ahead as one list in date order: the year opens its first row, later rows in that year
 * show their month. Each row says what it costs then and what it needs a month from now, and is
 * tagged with its area.
 */
export function RoadAhead({ road }: { road: Road }) {
  const rows = byYear(road.milestones).flatMap(({ year, items }) =>
    items.map((m, i) => ({ m, year: i === 0 ? year : null })),
  );
  return (
    <div className="flex flex-col gap-5">
      {rows.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          Nothing dated yet. Give a goal a date, or fill in the life plan, and
          it shows up here.
        </p>
      ) : (
        <ol className="ledger divide-y divide-separator" aria-label="The road ahead">
          {rows.map(({ m, year }) => (
            <li key={`${m.on}-${m.title}`}>
              <Link
                to={m.link}
                viewTransition
                className="group flex items-center gap-4 py-3 text-foreground no-underline"
              >
                <span
                  className={
                    year
                      ? "w-16 shrink-0 font-rounded text-[17px]"
                      : "w-16 shrink-0 text-[13px] tabular-nums text-muted-foreground"
                  }
                >
                  {year ?? monthShort(m.on.slice(0, 7), true)}
                </span>
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="flex items-center gap-1.5 text-[15px] font-medium">
                    <span className="truncate">{m.title}</span>
                    <ArrowRight
                      className="h-3.5 w-3.5 shrink-0 opacity-0 transition-opacity group-hover:opacity-60"
                      aria-hidden
                    />
                  </span>
                  <span className="footnote">
                    {monthShort(m.on.slice(0, 7), true)} ·{" "}
                    {SOURCE_NAME[m.source]}
                    {m.cost_paise > 0 && <> · {rupees(m.cost_paise)}</>}
                    {m.per_month_paise > 0 && (
                      <> · {rupees(m.per_month_paise)} a month from now</>
                    )}
                    {m.saved_paise > 0 && <> · {rupees(m.saved_paise)} saved</>}
                  </span>
                </span>
                <span
                  className="hidden shrink-0 rounded-full px-2.5 py-0.5 text-[12px] font-semibold sm:inline-flex"
                  style={{
                    color: AREA_COLOR[m.area],
                    background: `color-mix(in srgb, ${AREA_COLOR[m.area]} 14%, transparent)`,
                  }}
                >
                  {AREA_NAME[m.area]}
                </span>
              </Link>
            </li>
          ))}
        </ol>
      )}

      {road.prompts.length > 0 && (
        <div className="grid gap-3 sm:grid-cols-2">
          {road.prompts.map((p) => (
            <Link
              key={p.title}
              to={p.link}
              viewTransition
              className="group flex items-center justify-between gap-3 rounded-xl bg-fill px-4 py-3.5 text-foreground no-underline transition-colors hover:bg-brand-tint"
            >
              <span className="min-w-0">
                <span className="block text-[15px] font-medium">{p.title}</span>
                <span className="footnote block">{p.body}</span>
              </span>
              <ArrowRight
                aria-hidden
                className="h-4 w-4 shrink-0 text-brand-ink transition-transform group-hover:translate-x-0.5"
              />
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}
