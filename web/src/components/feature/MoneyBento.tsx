import { Link } from "react-router-dom";

import { Eyebrow } from "@/components/ui/panel";
import type { Accent } from "@/components/ui/accent";
import { formatCardPaise, useCards } from "@/hooks/useCards";
import { useDashboardHistory, useGoals, useSummary } from "@/hooks/usePlanner";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";
import { cn } from "@/utils/cn";

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** One KPI card: its dot and label, the figure, a caption, and its page at the foot. */
function Kpi({
  to,
  place,
  dot,
  label,
  value,
  caption,
  tone,
  className,
}: {
  to: string;
  place: string;
  dot: Accent;
  label: string;
  value: string;
  caption: string;
  tone?: "up" | "down";
  className?: string;
}) {
  return (
    <li className={cn("flex h-full min-w-0 flex-col justify-between gap-3 rounded-card border border-separator bg-card p-4 md:p-5", className)}>
      <div>
        <Eyebrow dot={dot}>{label}</Eyebrow>
        <p className="m-0 mt-2 font-metric text-metric-xl tabular-nums text-foreground">{value}</p>
        <p
          className={cn(
            "m-0 mt-1 text-body-sm",
            tone === "up" ? "text-accent-emerald" : tone === "down" ? "text-accent-red" : "text-muted-foreground",
          )}
        >
          {caption}
        </p>
      </div>
      <Link to={to} viewTransition className="self-start text-label-sm text-foreground no-underline hover:underline">
        Open {place} →
      </Link>
    </li>
  );
}

/**
 * Money at a glance, as a row of five KPI cards: net worth, this period's spending, what is locked
 * in deposits, the goals and the cards. Each card leads to its own page. Hidden until money is set up.
 */
export function MoneyBento() {
  const { data: summary } = useSummary();
  const { data: history } = useDashboardHistory(12);
  const { data: goals } = useGoals();
  const { data: cards } = useCards();
  if (!summary || isBlankSummary(summary)) return null;

  const months = history?.months ?? [];
  const latest = months.at(-1);
  const prev = months.at(-2);
  const change = latest && prev ? latest.net_worth_paise - prev.net_worth_paise : 0;

  const sp = summary.spending;
  const spentPct = sp.allowance_paise > 0 ? Math.round((sp.spent_paise / sp.allowance_paise) * 100) : 0;

  const open = (goals?.goals ?? []).filter((g) => g.status !== "done");
  const done = (goals?.goals ?? []).length - open.length;
  const target = open.reduce((t, g) => t + g.target_paise, 0);
  const saved = open.reduce((t, g) => t + Math.min(g.saved_paise, g.target_paise), 0);
  const goalPct = Math.round((saved / Math.max(1, target)) * 100);

  const due = (cards ?? []).reduce((t, c) => t + c.last_total_due_paise, 0);

  return (
    <section aria-label="Money at a glance">
      <ul className="m-0 grid list-none grid-cols-2 items-stretch gap-3 p-0 md:gap-4 lg:grid-cols-5">
        <Kpi
          to="/accounts"
          place="Accounts"
          dot="emerald"
          label="Net worth"
          className="col-span-2 lg:col-span-1"
          value={latest ? formatWholeINR(latest.net_worth_paise) : "–"}
          tone={change > 0 ? "up" : change < 0 ? "down" : undefined}
          caption={
            !latest
              ? "Add a balance to start"
              : change === 0
                ? "Steady since last month"
                : `${change > 0 ? "Up" : "Down"} ${formatWholeINR(Math.abs(change))} in 1 month`
          }
        />
        <Kpi
          to="/spending"
          place="Spending"
          dot={sp.overspend_paise > 0 ? "red" : "blue"}
          label={sp.tracked && sp.allowance_paise > 0 ? `Period spent · ${spentPct}%` : "Period spent"}
          value={sp.tracked ? formatWholeINR(sp.spent_paise) : "–"}
          caption={sp.tracked ? `of ${formatWholeINR(sp.allowance_paise)} this period` : "Update a card from your bank app to start"}
        />
        <Kpi
          to="/accounts"
          place="Accounts"
          dot="muted"
          label="Deposits"
          value={formatWholeINR(summary.pots.locked.total_paise)}
          caption={`Locked away in ${plural(summary.pots.locked.count, "deposit", "deposits")}`}
        />
        <Kpi
          to="/plan"
          place="Budget"
          dot="blue"
          label={open.length ? `Goals · ${goalPct}%` : "Goals"}
          value={open.length === 0 ? (done > 0 ? `${done} reached` : "–") : `${goalPct}%`}
          caption={
            open.length === 0
              ? done > 0
                ? "Every goal reached"
                : "Set a goal to save towards"
              : `Saved across ${plural(open.length, "open goal", "open goals")}`
          }
        />
        <Kpi
          to="/cards"
          place="Cards"
          dot="red"
          label="Cards due"
          value={due > 0 ? formatCardPaise(due) : "–"}
          caption={
            !cards || cards.length === 0
              ? "Add a card to see its dues"
              : due > 0
                ? `Due across ${plural(cards.length, "card", "cards")}`
                : "Nothing due"
          }
        />
      </ul>
    </section>
  );
}
