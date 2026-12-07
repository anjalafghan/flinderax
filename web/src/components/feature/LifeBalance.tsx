import { Eyebrow, PillLink, SectionHead, type Accent } from "@/components/ui/panel";
import { useLifeBalance } from "@/hooks/useLifeBalance";
import { formatCardPaise } from "@/hooks/useCards";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** One pillar: its dot and name, one figure, a caption, and the outlined pill into its tab. */
function Pillar({
  to,
  dot,
  name,
  figure,
  caption,
  cta,
}: {
  to: string;
  dot: Accent;
  name: string;
  figure: string;
  caption: string;
  cta: string;
}) {
  return (
    <li className="flex h-full flex-col justify-between gap-3 rounded-card border border-separator bg-card p-4 md:gap-4 md:p-5">
      <div className="flex flex-col gap-1">
        <Eyebrow dot={dot} plain>
          {name}
        </Eyebrow>
        <p className="m-0 font-metric text-metric-xl tabular-nums text-foreground">{figure}</p>
        <p className="m-0 text-body-sm text-muted-foreground">{caption}</p>
      </div>
      <PillLink to={to} className="self-start">
        {cta}
      </PillLink>
    </li>
  );
}

/**
 * The pillars: Money, Circle, Health and This week, one figure each, each card a way into its tab.
 * Only says what is true; until there is data it says how to start. Hidden before the money plan is
 * set up, where the setup steps say what to do.
 */
export function LifeBalance() {
  const b = useLifeBalance();
  if (!b.summary || isBlankSummary(b.summary)) return null;

  const dates = b.people.filter((i) => i.kind === "date").length;
  const birthdays = b.people.filter((i) => i.kind === "birthday").length;
  const followUps = b.people.filter((i) => i.kind === "follow_up").length;
  const peopleCaption =
    b.people.length === 0
      ? "Nothing planned in two weeks"
      : [
          dates && plural(dates, "date", "dates"),
          birthdays && plural(birthdays, "birthday", "birthdays"),
          followUps && plural(followUps, "catch-up", "catch-ups"),
        ]
          .filter(Boolean)
          .join(", ");
  const cardsWithDue = (b.cards ?? []).filter((c) => c.last_total_due_paise > 0).length;

  return (
    <section aria-labelledby="balance-h" className="flex flex-col gap-3 md:gap-4">
      <SectionHead id="balance-h" title="Life in balance · Pillars" note={<span className="max-sm:hidden">Money · Circle · Health · Cards</span>} />
      <ul className="m-0 grid list-none grid-cols-2 items-stretch gap-3 p-0 md:gap-4 lg:grid-cols-4">
        <Pillar
          to="/money"
          dot="red"
          name="Money"
          figure={b.latest ? formatWholeINR(b.latest.net_worth_paise) : "Money"}
          caption={
            !b.latest
              ? "Add a balance to start"
              : b.change === 0
                ? "Net worth, steady"
                : `Net worth ${b.change > 0 ? "up" : "down"} ${formatWholeINR(Math.abs(b.change))}`
          }
          cta="Open Money"
        />
        <Pillar
          to="/people"
          dot="emerald"
          name="Circle"
          figure={`${b.people.length} coming`}
          caption={peopleCaption}
          cta="Open Circle"
        />
        <Pillar
          to="/health"
          dot="blue"
          name="Health"
          figure={
            b.healthPct === null && !b.list.length
              ? "Health"
              : [b.list.length ? `${b.ok}/${b.list.length}` : null, b.healthPct === null ? null : `${b.healthPct}%`]
                  .filter(Boolean)
                  .join(" · ")
          }
          caption={
            b.healthPct === null && !b.list.length
              ? "Pick a food habit to track"
              : [
                  b.list.length ? `${b.ok} of ${b.list.length} rhythms on track` : null,
                  b.healthPct === null ? null : `${b.healthPct}% food goals`,
                ]
                  .filter(Boolean)
                  .join(" · ")
          }
          cta="Open Health"
        />
        <Pillar
          to="/cards"
          dot="shade"
          name="This week"
          figure={b.due > 0 ? formatCardPaise(b.due) : "₹0"}
          caption={b.due > 0 ? `Due across ${plural(cardsWithDue, "card", "cards")}` : "Nothing due on the cards"}
          cta="Open Cards"
        />
      </ul>
    </section>
  );
}
