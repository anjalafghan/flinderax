import { useQuery } from "@tanstack/react-query";
import { Panel } from "@/components/ui/panel";
import api from "@/services/api";
import type { CalendarTarget } from "@/services/generated";
import { moneyKeys } from "./api";
import { inr } from "./format";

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
        Targets assume pay and contributions arrive and goals are funded as planned. Annual bills are spread over months.
        Check Today for available cash. Shared carry and personal rollover are excluded here.
      </p>
      {data.map((m) => (
        <details key={m.month} className="border-t border-separator py-2">
          <summary className="cursor-pointer py-1">
            {m.month} · {m.remaining_paise < 0 ? "Short by" : "After allocations"} {inr(Math.abs(m.remaining_paise))}
          </summary>
          <dl className="mt-3 space-y-2 text-body-sm">
            <Line label="Expected own income" value={m.own_income_paise} />
            <Line label="Needs" value={m.needs_paise} />
            <Line label="Savings payments" value={m.investments_paise} />
            <Line label="Card EMIs" value={m.card_emi_paise} />
            <Line label="Goals from savings" value={m.savings_goals_paise} />
            <Line label="Your lifestyle target" value={m.lifestyle_paise} />
            <Line label="Your share of Dates" value={m.dates_own_paise} />
            <Line label="Expected partner share" value={m.partner_expected_paise} />
            <Line label="Shared deposit" value={m.dates_deposit_paise} />
            <Line label="Dates after deposit" value={m.dates_target_paise} />
            <Line label="Myself after plans" value={m.personal_paise} />
            {m.personal_gap_paise > 0 && <Line label="Lifestyle shortfall" value={m.personal_gap_paise} />}
          </dl>
          {m.goals.length > 0 && <h3 className="mt-4 font-semibold">Goal contributions already included</h3>}
          <dl>{m.goals.map((g) => <Line key={g.id} label={g.name} value={g.this_month_paise} />)}</dl>
        </details>
      ))}
    </Panel>
  );
}

function Line({ label, value }: { label: string; value: number }) {
  return <div className="flex justify-between gap-3"><dt>{label}</dt><dd className="tabular-nums">{inr(value)}</dd></div>;
}
