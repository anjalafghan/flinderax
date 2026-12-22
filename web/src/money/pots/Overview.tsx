import { personalOver } from "./usage";
import { useState } from "react";
import { Link } from "react-router-dom";
import { UserRound, Wallet, ArrowUpRight } from "lucide-react";
import { usePlan, useAccounts } from "../api";
import { DailyFocus } from "../daily/DailyFocus";
import { TakeBackSheet } from "../wants/TakeBackSheet";
import { inr, shortDate } from "../format";
import { HowLine } from "../HowLine";
import { Progress } from "./Progress";
import { useToday } from "@/today/api";
import { WeekTicks } from "@/today/WeekTicks";
import type { EnvelopeOut, Plan } from "@/services/generated";
import "./overview.css";

export function Locations({ plan }: { plan: Plan }) {
  const accounts = useAccounts();
  return (
    <div className="joy-summary">
      <details className="joy-block">
        <summary>Accounts &amp; card balances</summary>
        {plan.accounts.map((a) => {
          const meta = accounts.data?.find?.((x) => x.account_id === a.account_id);
          const role =
            meta?.kind === "wallet" && meta.default_category === "office_travel"
              ? "Office travel only · excluded from ready cash"
              : a.role === "spending"
              ? "Spending · before commitments"
              : a.role === "reserve"
              ? "Reserve · includes earmarks"
              : meta?.kind?.toUpperCase() || "Other account";
          return (
            <Link className="joy-line" key={a.account_id} to={"/money/accounts#account-" + a.account_id}>
              <span>
                {a.name}
                <small>{role}</small>
              </span>
              <b>{inr(a.balance_paise)}</b>
              <ArrowUpRight size={15} />
            </Link>
          );
        })}
        {plan.cards?.map((c) => (
          <Link key={c.card_id} className="joy-line" to={"/money/cards/" + c.card_id}>
            <span>
              {c.name}
              <small>{c.evidence?.projected_due ? "Projected due" : "Due now"} · Next estimate {inr(c.next_bill_est_paise)}</small>
            </span>
            <b>{inr(c.due_now_paise)}</b>
            <ArrowUpRight size={15} />
          </Link>
        ))}
      </details>
      <details className="joy-block">
        <summary>Fixed payments · {inr(plan.fixed_left_paise)} left</summary>
        {plan.period.next_income && (
          <p>Next expected pay · {shortDate(plan.period.next_income.arrives)}. Check the bank credit before spending it.</p>
        )}
        {plan.fixed?.map((f) => (
          <Link key={f.commitment_id} className="joy-line" to="/money/fixed">
            <span>
              {f.label}
              <small>{inr(f.amount_paise)} planned</small>
            </span>
            <b>{inr(f.left_paise)} left</b>
          </Link>
        ))}
        <details>
          <summary>How much is free to spend?</summary>
          <HowLine how={plan.safe_to_spend.how} />
        </details>
        <Link className="joy-line" to="/money/transactions">
          Review activity & categories <ArrowUpRight size={16} />
        </Link>
      </details>
    </div>
  );
}

export function PersonalOverview() {
  const query = usePlan();
  const today = useToday();
  const [selected, select] = useState<EnvelopeOut | null>(null);
  const plan = query.data;
  if (!plan) return query.error ? <p role="alert">{query.error.message}</p> : null;
  const over = personalOver(plan);
  const envelopes = plan.wants?.envelopes?.filter((e) => e.funded_paise > 0) ?? [];
  return (
    <div className="joy-summary" id="cover">
      <section className="joy-block">
        <h2>
          <UserRound size={18} /> Myself
        </h2>
        <strong className="joy-number">{inr(plan.safe_to_spend.paise)}</strong>
        <p>Available now · {inr(plan.spending.personal_allowance_paise)} allowance</p>
        {plan.daily ? <DailyFocus plan={plan} /> : over > 0 && (
          <div className="check-gap">
            <b className="concern">{inr(over)} over your personal budget</b>
            <p>Check the payments first. To cover past spending, choose an envelope and preview the impact before confirming.</p>
            {envelopes.map((e) => (
              <button type="button" key={e.id} className="joy-line" onClick={() => select(e)}>
                Review {e.name}
                <b>{inr(e.funded_paise)}</b>
                <ArrowUpRight size={16} />
              </button>
            ))}
            <Link className="joy-line" to="/money/budget">
              Review the budget & take-backs ↗
            </Link>
          </div>
        )}
        <details>
          <summary>How the allowance adds up</summary>
          <HowLine how={plan.budget.personal.how} />
        </details>
        <Link className="joy-line" to="/money/transactions">
          Check spending <ArrowUpRight size={16} />
        </Link>
      </section>
      <section className="joy-block">
        <h2>
          <Wallet size={18} /> Saving for
        </h2>
        {plan.funding?.goals.map((g) => (
          <Link key={g.goal_id} className="joy-goal" to="/money/goals">
            <b>{g.name}</b>
            <Progress name={g.name} amount={g.funded_paise} total={g.target_paise} verb="funded" />
            {g.target_paise <= 0 && <small>{inr(g.funded_paise)} funded · no target</small>}
            {g.awaiting_paise > 0 && <small>{inr(g.awaiting_paise)} more is promised but isn't in the bank yet</small>}
          </Link>
        ))}
        {!plan.budget.goals.length && <Link to="/money/goals">Set a goal ↗</Link>}
      </section>
      {today.data && <WeekTicks week={today.data.week} treatJarPaise={today.data.treat_jar_paise} />}
      {selected && <TakeBackSheet envelope={selected} onClose={() => select(null)} />}
    </div>
  );
}
