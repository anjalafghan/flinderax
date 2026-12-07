import type { ReactNode } from "react";
import { Link } from "react-router-dom";

import { MagicCard } from "@/components/ui/magic-card";
import { NumberTicker } from "@/components/magicui/number-ticker";
import { Ring } from "@/components/ui/ring";
import { Bar, Eyebrow } from "@/components/ui/panel";
import { ACCENT_VAR, type Accent } from "@/components/ui/accent";
import { Sparkline } from "@/components/feature/LifeBalance";
import { formatCardPaise, useCards } from "@/hooks/useCards";
import { useDashboardHistory, useGoals, useSummary } from "@/hooks/usePlanner";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** One KPI: a Magic Card with its colour dot, the figure rolling in, a caption and a small drawing. */
function Kpi({
  to,
  dot,
  label,
  paise,
  text,
  caption,
  art,
  className,
}: {
  to: string;
  dot: Accent;
  label: string;
  /** Rolls in when set; else `text` is shown as is. */
  paise?: number;
  text: string;
  caption: string;
  art?: ReactNode;
  className?: string;
}) {
  return (
    <MagicCard
      className={`rounded-2xl ring-1 ring-separator ${className ?? ""}`}
      gradientSize={200}
      gradientColor="hsl(var(--foreground) / 0.05)"
      gradientFrom={ACCENT_VAR[dot]}
      gradientTo="hsl(var(--separator))"
    >
      <Link to={to} viewTransition className="flex h-full min-h-[9.5rem] flex-col gap-3 p-5 text-foreground no-underline">
        <span className="flex items-start justify-between gap-2">
          <Eyebrow dot={dot}>{label}</Eyebrow>
          {art}
        </span>
        <span className="mt-auto font-metric text-[26px] font-semibold leading-none tabular-nums">
          {paise !== undefined && paise > 0 ? (
            <>
              <span className="sr-only">{text}</span>
              <NumberTicker aria-hidden value={paise} format={(n) => formatWholeINR(Math.round(n))} />
            </>
          ) : (
            text
          )}
        </span>
        <span className="text-[12px] leading-4 text-muted-foreground">{caption}</span>
      </Link>
    </MagicCard>
  );
}

/**
 * Money at a glance, as a row of KPI cards: net worth, this period's spending, what is locked away,
 * the goals and the cards. Each card leads to its own page. Hidden until money is set up.
 */
export function MoneyBento() {
  const { data: summary } = useSummary();
  const { data: history } = useDashboardHistory(12);
  const { data: goals } = useGoals();
  const { data: cards } = useCards();
  if (!summary || isBlankSummary(summary)) return null;

  const months = history?.months ?? [];
  const latest = months.at(-1);
  const change = latest && months.length > 1 ? latest.net_worth_paise - months[0].net_worth_paise : 0;

  const sp = summary.spending;
  const spentPct = sp.allowance_paise > 0 ? (sp.spent_paise / sp.allowance_paise) * 100 : 0;

  const open = (goals?.goals ?? []).filter((g) => g.status !== "done");
  const done = (goals?.goals ?? []).length - open.length;
  const target = open.reduce((t, g) => t + g.target_paise, 0);
  const saved = open.reduce((t, g) => t + Math.min(g.saved_paise, g.target_paise), 0);
  const goalPct = (saved / Math.max(1, target)) * 100;

  const due = (cards ?? []).reduce((t, c) => t + c.last_total_due_paise, 0);

  return (
    <section aria-label="Money at a glance">
      <div className="grid grid-cols-2 gap-3 md:gap-4 lg:grid-cols-5">
        <Kpi
          to="/accounts"
          dot="red"
          label="Net worth"
          className="col-span-2 lg:col-span-1"
          paise={latest?.net_worth_paise}
          text={latest ? formatWholeINR(latest.net_worth_paise) : "Net worth"}
          caption={
            !latest
              ? "Add a balance to start"
              : change === 0
                ? "Net worth, steady over the year"
                : `Net worth, ${change > 0 ? "up" : "down"} ${formatWholeINR(Math.abs(change))} in ${plural(months.length - 1, "month", "months")}`
          }
          art={<Sparkline values={months.map((m) => m.net_worth_paise)} />}
        />
        <Kpi
          to="/spending"
          dot="blue"
          label="Spent"
          paise={sp.tracked ? sp.spent_paise : undefined}
          text={sp.tracked ? formatWholeINR(sp.spent_paise) : "Spending"}
          caption={
            sp.tracked
              ? `Spent of ${formatWholeINR(sp.allowance_paise)} this period`
              : "Update a card from your bank app to start"
          }
          art={
            sp.tracked && sp.allowance_paise > 0 ? (
              <Ring
                value={spentPct}
                size={36}
                color={sp.overspend_paise > 0 ? ACCENT_VAR.red : ACCENT_VAR.blue}
                track="hsl(var(--raised))"
                label={`${Math.round(spentPct)}% of the allowance spent`}
              />
            ) : null
          }
        />
        <Kpi
          to="/accounts"
          dot="ink"
          label="Locked away"
          paise={summary.pots.locked.total_paise}
          text={formatWholeINR(summary.pots.locked.total_paise)}
          caption={`Locked away in ${plural(summary.pots.locked.count, "deposit", "deposits")}`}
        />
        <Kpi
          to="/plan"
          dot="emerald"
          label="Goals"
          text={open.length === 0 ? (done > 0 ? `${done} reached` : "Goals") : `${Math.round(goalPct)}%`}
          caption={
            open.length === 0
              ? done > 0
                ? "Every goal reached"
                : "Set a goal to save towards"
              : `Saved across ${plural(open.length, "open goal", "open goals")}`
          }
          art={open.length === 0 ? null : <Bar pct={goalPct} accent="emerald" className="mt-1.5 w-14" />}
        />
        <Kpi
          to="/cards"
          dot="muted"
          label="Cards"
          text={due > 0 ? formatCardPaise(due) : "Cards"}
          caption={
            !cards || cards.length === 0
              ? "Add a card to see its dues"
              : due > 0
                ? `Due across ${plural(cards.length, "card", "cards")}`
                : "Nothing due"
          }
        />
      </div>
    </section>
  );
}
