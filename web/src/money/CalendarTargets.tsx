import { useQuery } from "@tanstack/react-query";
import { Panel } from "@/components/ui/panel";
import api from "@/services/api";
import type { CalendarTarget } from "@/services/generated";
import { moneyKeys } from "./api";
import { inr, monthAndYear } from "./format";

export function CalendarTargets() {
  const { data, error } = useQuery({
    queryKey: [...moneyKeys.plan, "calendar"],
    queryFn: () => api.get<CalendarTarget[]>("/api/money/calendar").then((r) => r.data),
  });
  if (error) return <p role="alert">Couldn’t load calendar projections. Try refreshing.</p>;
  if (!Array.isArray(data)) return null;
  return (
    <Panel className="flex flex-col gap-3">
      <h2 className="text-title-md font-semibold">The next 12 months</h2>
      <p className="text-body-sm text-muted-foreground">
        Assumes income arrives, goals are funded and recurring purchases renew. Includes saved pauses and annual bill provisions.
        Check Today for available cash. Shared carry and personal rollover are excluded here.
      </p>
      {data.map((m, index) => (
        <details key={m.month} className="border-t border-separator py-2">
          <summary className="cursor-pointer py-1">
            <span className="font-semibold">{monthAndYear(m.month)}</span>
            <span className="mt-1 flex flex-wrap justify-between gap-x-3 text-body-sm tabular-nums">
              <span>Myself {inr(m.personal_paise)}</span>
              <span>Dates {inr(m.dates_target_paise)}</span>
            </span>
            {m.remaining_paise < 0 && <span className="text-accent-red">Short by {inr(-m.remaining_paise)}</span>}
            {m.personal_gap_paise > 0 && <span className="text-accent-red">Lifestyle shortfall {inr(m.personal_gap_paise)}</span>}
          </summary>
          {index > 0 && <Changes month={m} previous={data[index - 1]!} />}
          <h3 className="mt-4 font-semibold">Where your pay goes</h3>
          <dl className="mt-3 space-y-2 text-body-sm">
            <Line label="Expected own income" value={m.own_income_paise} />
            <Line label="Bills and other needs" value={m.needs_paise} />
            <Line label="Savings payments" value={m.investments_paise} />
            <Line label="Card EMIs" value={m.card_emi_paise} />
            <Line label="Needs goals and reserves" value={m.savings_goals_paise} />
            <Line label="Your lifestyle target" value={m.lifestyle_paise} />
            {m.treat_paise > 0 && <Line label="Treat Jar" value={m.treat_paise} />}
            <Line label="Left after what is promised" value={m.remaining_paise} />
          </dl>
          <h3 className="mt-4 font-semibold">Inside the lifestyle target</h3>
          <dl className="mt-3 space-y-2 text-body-sm">
            <Line label="Myself after plans" value={m.personal_paise} />
            <Line label="Personal plans and wants" value={m.lifestyle_paise - m.dates_own_paise - m.personal_paise + m.personal_gap_paise} />
            <Line label="Your share of Dates" value={m.dates_own_paise} />
          </dl>
          <h3 className="mt-4 font-semibold">Shared Dates budget</h3>
          <dl className="mt-3 space-y-2 text-body-sm">
            <Line label="Your contribution" value={m.dates_own_paise} />
            <Line label="Expected partner share" value={m.partner_expected_paise} />
            <Line label="Shared deposit" value={-m.dates_deposit_paise} />
            <Line label="Dates after deposit" value={m.dates_target_paise} />

          </dl>
          {m.goals.length > 0 && <h3 className="mt-4 font-semibold">Goal contributions already included</h3>}
          <dl>{m.goals.map((g) => <Line key={g.id} label={g.status === "skipped" ? g.name + " · paused" : g.name} value={g.this_month_paise} />)}</dl>
        </details>
      ))}
    </Panel>
  );
}

function Line({ label, value }: { label: string; value: number }) {
  return <div className="flex justify-between gap-3"><dt>{label}</dt><dd className="tabular-nums">{inr(value)}</dd></div>;
}

function Changes({ month, previous }: { month: CalendarTarget; previous: CalendarTarget }) {
  const lines: [string, number][] = [
    ["Myself", month.personal_paise - previous.personal_paise],
    ["Card EMIs", month.card_emi_paise - previous.card_emi_paise],
    ["Bills and other needs", month.needs_paise - previous.needs_paise],
    ["Treat Jar", month.treat_paise - previous.treat_paise],
  ];
  for (const g of month.goals) {
    const prior = previous.goals.find((item) => item.id === g.id);
    lines.push([g.name, g.this_month_paise - (prior?.this_month_paise ?? 0)]);
  }
  const changes = lines.filter(([, amount]) => Math.abs(amount) >= 100);
  if (!changes.length) return null;
  return (
    <section className="mt-3 rounded-xl border border-separator p-3 text-body-sm">
      <h3 className="mb-2 font-semibold">Changes of ₹1 or more since {monthAndYear(previous.month)}</h3>
      <dl className="space-y-1">
        {changes.map(([label, delta], i) => (
          <div key={i} className="flex justify-between gap-3">
            <dt>{label}</dt>
            <dd className="tabular-nums">{delta > 0 ? "+" : ""}{inr(delta)}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
