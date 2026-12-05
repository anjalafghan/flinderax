import { BentoCard, BentoGrid } from "@/components/ui/bento-grid";
import { Ring } from "@/components/ui/ring";
import { Sparkline } from "@/components/feature/LifeBalance";
import { Art, CardsIcon, GoalsIcon, LockedIcon, MoneyIcon, SpendIcon } from "@/components/feature/bento-parts";
import { formatCardPaise, useCards } from "@/hooks/useCards";
import { useDashboardHistory, useGoals, useSummary } from "@/hooks/usePlanner";
import { cn } from "@/utils/cn";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";

/** The cards sit on the app's own card colour, not Magic UI's page background. */
const CARD = "bg-card dark:bg-card";

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/**
 * Money at a glance, as a Magic UI Bento grid: net worth, this period's spending, what is locked
 * away, the goals and the cards. Each card leads to its own page. Hidden until money is set up.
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

  const due = (cards ?? []).reduce((t, c) => t + c.last_total_due_paise, 0);

  return (
    <section aria-label="Money at a glance">
      <BentoGrid className="auto-rows-[13.5rem] grid-cols-2 gap-3 lg:grid-cols-3 lg:gap-4">
        <BentoCard
          className={cn(CARD, "col-span-2")}
          Icon={MoneyIcon}
          name={latest ? formatWholeINR(latest.net_worth_paise) : "Net worth"}
          description={
            !latest
              ? "Add a balance to start"
              : change === 0
                ? "Net worth, steady over the year"
                : `Net worth, ${change > 0 ? "up" : "down"} ${formatWholeINR(Math.abs(change))} in ${plural(months.length - 1, "month", "months")}`
          }
          href="/accounts"
          cta="Open Accounts"
          background={
            <Art>
              <Sparkline values={months.map((m) => m.net_worth_paise)} color="hsl(var(--sys-green))" />
            </Art>
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1 lg:row-span-2")}
          Icon={SpendIcon}
          name={sp.tracked ? formatWholeINR(sp.spent_paise) : "Spending"}
          description={
            sp.tracked
              ? `Spent of ${formatWholeINR(sp.allowance_paise)} this period`
              : "Update a card from your bank app to start"
          }
          href="/spending"
          cta="Open Spending"
          background={
            sp.tracked && sp.allowance_paise > 0 ? (
              <div className="absolute inset-x-0 top-6 hidden justify-center lg:flex">
                <Ring
                  value={spentPct}
                  size={150}
                  color={sp.overspend_paise > 0 ? "hsl(var(--warn))" : "hsl(var(--tint))"}
                  label={`${Math.round(spentPct)}% of the allowance spent`}
                >
                  <span className="font-rounded text-[28px]">{Math.round(spentPct)}%</span>
                </Ring>
              </div>
            ) : null
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1")}
          Icon={LockedIcon}
          name={formatWholeINR(summary.pots.locked.total_paise)}
          description={`Locked away in ${plural(summary.pots.locked.count, "deposit", "deposits")}`}
          href="/accounts"
          cta="Open Accounts"
          background={null}
        />
        <BentoCard
          className={cn(CARD, "col-span-1")}
          Icon={GoalsIcon}
          name={open.length === 0 ? (done > 0 ? `${done} reached` : "Goals") : `${Math.round((saved / Math.max(1, target)) * 100)}%`}
          description={
            open.length === 0
              ? done > 0
                ? "Every goal reached"
                : "Set a goal to save towards"
              : `Saved across ${plural(open.length, "open goal", "open goals")}`
          }
          href="/plan"
          cta="Open Budget"
          background={
            open.length === 0 ? null : (
              <Art>
                <Ring value={(saved / Math.max(1, target)) * 100} size={48} color="hsl(var(--sys-orange))" label="Saved towards open goals" />
              </Art>
            )
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1 lg:col-span-3")}
          Icon={CardsIcon}
          name={due > 0 ? formatCardPaise(due) : "Cards"}
          description={
            !cards || cards.length === 0
              ? "Add a card to see its dues"
              : due > 0
                ? `Due across ${plural(cards.length, "card", "cards")}`
                : "Nothing due"
          }
          href="/cards"
          cta="Open Cards"
          background={null}
        />
      </BentoGrid>
    </section>
  );
}
