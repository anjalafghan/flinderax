
import { Ring } from "@/components/ui/ring";
import { BentoCard, BentoGrid } from "@/components/ui/bento-grid";
import { Art, CardsIcon, GrowthIcon, HealthIcon, MoneyIcon, PeopleIcon } from "@/components/feature/bento-parts";
import { formatCardPaise, useCards } from "@/hooks/useCards";
import { cn } from "@/utils/cn";
import { Milestone } from "@/components/feature/Milestone";
import { useDashboardHistory, useSummary } from "@/hooks/usePlanner";
import { useComingUp } from "@/services/comingUp";
import { useDiet } from "@/services/diet";
import { useHabits } from "@/services/habits";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";
import { localIsoDate } from "@/utils/planner";

/** A small line through the last few months, ending in a dot. */
export function Sparkline({ values, color = "hsl(var(--tint))" }: { values: number[]; color?: string }) {
  if (values.length < 2) return null;
  const min = Math.min(...values);
  const span = Math.max(...values) - min || 1;
  const pts = values.map((v, i) => [2 + (i * 60) / (values.length - 1), 26 - ((v - min) / span) * 22]);
  const [lx, ly] = pts[pts.length - 1];
  return (
    <svg width="64" height="30" viewBox="0 0 64 30" aria-hidden className="shrink-0">
      <polyline
        points={pts.map((p) => p.join(",")).join(" ")}
        fill="none"
        stroke={color}
        strokeWidth="2"
        strokeLinejoin="round"
        strokeLinecap="round"
      />
      <circle cx={lx} cy={ly} r="3" fill={color} />
    </svg>
  );
}

/** The cards sit on the app's own card colour, not Magic UI's page background. */
const CARD = "bg-card dark:bg-card";

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}


/**
 * Life in balance, as a Magic UI Bento grid: money, people, health, growth and cards, one figure
 * each. Each card links to where its detail lives and only says what is true; until there is data it says how to
 * start. Hidden before the money plan is set up, where the setup steps say what to do.
 */
export function LifeBalance() {
  const { data: summary } = useSummary();
  const { data: history } = useDashboardHistory(6);
  const { data: coming } = useComingUp();
  const { data: diet } = useDiet();
  const { data: habits } = useHabits();
  const { data: cards } = useCards();

  // Growth: every rhythm on track is worth a moment, once a month.
  const list = habits?.habits ?? [];
  const ok = list.filter((h) => h.status === "ok").length;
  const allOk = list.length >= 3 && ok === list.length;

  // Health: days hit this week against the targets of the active food habits.
  const active = (diet?.habits ?? []).filter((h) => h.active && h.target_days > 0);
  const target = active.reduce((a, h) => a + h.target_days, 0);
  const hit = active.reduce(
    (a, h) => a + Math.min(h.target_days, diet?.week.entries.find((e) => e.habit_id === h.id)?.days_hit ?? 0),
    0,
  );
  const healthPct = target > 0 ? Math.round((hit / target) * 100) : null;

  if (!summary || isBlankSummary(summary)) return null;

  const months = history?.months ?? [];
  const latest = months.at(-1);
  const change = latest && months.length > 1 ? latest.net_worth_paise - months[0].net_worth_paise : 0;

  const people = (coming ?? []).filter((i) => i.kind === "date" || i.kind === "birthday" || i.kind === "follow_up");
  const dates = people.filter((i) => i.kind === "date").length;
  const birthdays = people.filter((i) => i.kind === "birthday").length;
  const followUps = people.filter((i) => i.kind === "follow_up").length;
  const peopleCaption =
    people.length === 0
      ? "Nothing planned in two weeks"
      : [
          dates && plural(dates, "date", "dates"),
          birthdays && plural(birthdays, "birthday", "birthdays"),
          followUps && plural(followUps, "catch-up", "catch-ups"),
        ]
          .filter(Boolean)
          .join(", ");

  const due = (cards ?? []).reduce((t, c) => t + c.last_total_due_paise, 0);

  return (
    <section aria-labelledby="balance-h">
      <Milestone id={allOk ? `habits:all:${localIsoDate().slice(0, 7)}` : null} reached={allOk} />
      <Milestone id={diet ? `diet:${diet.week.week_start}` : null} reached={healthPct === 100} />
      <h2 id="balance-h" className="section-head">
        Life in balance
      </h2>
      <BentoGrid className="auto-rows-[13.5rem] grid-cols-2 gap-3 lg:grid-cols-3 lg:gap-4">
        <BentoCard
          className={cn(CARD, "col-span-2")}
          Icon={MoneyIcon}
          name={latest ? formatWholeINR(latest.net_worth_paise) : "Money"}
          description={
            !latest
              ? "Add a balance to start"
              : change === 0
                ? "Net worth, steady"
                : `Net worth ${change > 0 ? "up" : "down"} ${formatWholeINR(Math.abs(change))}`
          }
          href="/money"
          cta="Open Money"
          background={
            <Art>
              <Sparkline values={months.map((m) => m.net_worth_paise)} color="hsl(var(--sys-green))" />
            </Art>
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1")}
          Icon={PeopleIcon}
          name={`${people.length} coming`}
          description={peopleCaption}
          href="/people"
          cta="Open Circle"
          background={null}
        />
        <BentoCard
          className={cn(CARD, "col-span-1")}
          Icon={HealthIcon}
          name={healthPct === null ? "Health" : `${healthPct}%`}
          description={healthPct === null ? "Pick a food habit to track" : "Of this week's food goals"}
          href="/health"
          cta="Open Health"
          background={
            healthPct === null ? null : (
              <Art>
                <Ring value={healthPct} size={48} color="hsl(var(--sys-orange))" label={`${healthPct}% of this week's food goals`} />
              </Art>
            )
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1")}
          Icon={GrowthIcon}
          name={list.length === 0 ? "Growth" : `${ok} of ${list.length}`}
          description={list.length === 0 ? "Rhythms appear as you add data" : "Rhythms on track"}
          href="/week"
          cta="This week"
          background={
            list.length === 0 ? null : (
              <Art>
                <Ring value={(ok / list.length) * 100} size={48} color="hsl(var(--sys-blue))" label={`${ok} of ${list.length} rhythms on track`} />
              </Art>
            )
          }
        />
        <BentoCard
          className={cn(CARD, "col-span-1")}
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
