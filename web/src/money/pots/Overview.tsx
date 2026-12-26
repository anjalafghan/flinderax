import { Link } from "react-router-dom";
import { ArrowUpRight } from "lucide-react";
import { useAccounts } from "../api";
import { inr, shortDate } from "../format";
import { HowLine } from "../HowLine";
import type { Plan } from "@/services/generated";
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
              ? "Reserve · includes money kept for goals and bills"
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
