import type { ReactNode } from "react";
import { Link } from "react-router-dom";
import { ArrowUpRight } from "lucide-react";

import { MagicCard } from "@/components/ui/magic-card";
import { Ring } from "@/components/ui/ring";
import { Bar, Eyebrow } from "@/components/ui/panel";
import { ACCENT_VAR, type Accent } from "@/components/ui/accent";
import { useLifeBalance } from "@/hooks/useLifeBalance";
import { formatCardPaise } from "@/hooks/useCards";
import { localIsoDate } from "@/utils/planner";
import { Milestone } from "@/components/feature/Milestone";
import { formatWholeINR } from "@/utils/money";
import { isBlankSummary } from "@/utils/setup";

/** A small line through the last few months, ending in a dot. */
export function Sparkline({ values, color = ACCENT_VAR.red }: { values: number[]; color?: string }) {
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

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** One pillar: a Magic Card that lights under the pointer, with its colour dot, figure, caption and way in. */
function Pillar({
  to,
  dot,
  name,
  figure,
  caption,
  cta,
  art,
}: {
  to: string;
  dot: Accent;
  name: string;
  figure: ReactNode;
  caption: string;
  cta: string;
  art?: ReactNode;
}) {
  return (
    <MagicCard
      className="rounded-2xl ring-1 ring-separator"
      gradientSize={220}
      gradientColor="hsl(var(--foreground) / 0.06)"
      gradientFrom={ACCENT_VAR[dot]}
      gradientTo="hsl(var(--separator))"
    >
      <Link to={to} viewTransition className="flex h-full min-h-[11.5rem] flex-col gap-3 p-5 text-foreground no-underline">
        <div className="flex items-start justify-between gap-2">
          <Eyebrow dot={dot}>{name}</Eyebrow>
          {art}
        </div>
        <p className="m-0 mt-auto font-metric text-[26px] font-semibold leading-none tabular-nums">{figure}</p>
        <p className="m-0 text-[13px] text-muted-foreground">{caption}</p>
        <span className="inline-flex items-center gap-1 text-[12px] font-semibold">
          {cta}
          <ArrowUpRight className="h-3.5 w-3.5 transition-transform group-hover:-translate-y-0.5 group-hover:translate-x-0.5" aria-hidden />
        </span>
      </Link>
    </MagicCard>
  );
}

/**
 * The four pillars: Money, Health, Circle and This week, one figure each, each card a way into its
 * tab. Only says what is true; until there is data it says how to start. Hidden before the money
 * plan is set up, where the setup steps say what to do.
 */
export function LifeBalance() {
  const b = useLifeBalance();
  const allOk = b.list.length >= 3 && b.ok === b.list.length;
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

  return (
    <section aria-labelledby="balance-h">
      <Milestone id={allOk ? `habits:all:${localIsoDate().slice(0, 7)}` : null} reached={allOk} />
      <Milestone id={b.diet ? `diet:${b.diet.week.week_start}` : null} reached={b.healthPct === 100} />
      <h2 id="balance-h" className="section-head">
        The four pillars
      </h2>
      <div className="grid grid-cols-2 gap-3 md:gap-4 lg:grid-cols-4">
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
          art={<Sparkline values={b.months.map((m) => m.net_worth_paise)} />}
        />
        <Pillar
          to="/health"
          dot="blue"
          name="Health"
          figure={b.healthPct === null ? "Health" : `${b.healthPct}%`}
          caption={b.healthPct === null ? "Pick a food habit to track" : "Of this week's food goals"}
          cta="Open Health"
          art={
            b.healthPct === null ? null : (
              <Ring value={b.healthPct} size={40} color={ACCENT_VAR.blue} track="hsl(var(--raised))" label={`${b.healthPct}% of this week's food goals`} />
            )
          }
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
          to="/week"
          dot="ink"
          name="This week"
          figure={b.list.length === 0 ? "Rhythms" : `${b.ok} of ${b.list.length}`}
          caption={
            b.list.length === 0
              ? "Rhythms appear as you add data"
              : b.due > 0
                ? `Rhythms on track · ${formatCardPaise(b.due)} due on cards`
                : "Rhythms on track"
          }
          cta="This week"
          art={b.list.length ? <Bar pct={(b.ok / b.list.length) * 100} className="mt-1.5 w-16" /> : null}
        />
      </div>
    </section>
  );
}
