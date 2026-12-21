import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { Panel, pillClass } from "@/components/ui/panel";
import api from "@/services/api";
import type { Groceries, GroceryChoice, TxnRow } from "@/services/generated";
import { moneyKeys, useWrite } from "./api";
import { inr } from "./format";

const path = "/api/money/groceries";
function useGroceries() {
  return useQuery({
    queryKey: [...moneyKeys.plan, "groceries"],
    queryFn: () => api.get<Groceries | null>(path).then((r) => r.data),
  });
}

export function HouseholdBalance() {
  const { data: g, error } = useGroceries();
  if (error) return <p role="alert">Couldn’t check grocery repayments.</p>;
  if (!g || (!g.outstanding_paise && !g.restored_paise && !g.unmatched?.length)) return null;
  return (
    <Panel className="flex flex-col gap-2">
      <strong>Collect from parents · {inr(g.outstanding_paise)}</strong>
      <p>Groceries hold personal money until repaid. {inr(g.restored_paise)} returned to Myself this month.</p>
      {g.unmatched.length > 0 && <p role="alert">A previous repayment needs review. It no longer matches the grocery balance.</p>}
      <Link className="underline" to="/money/transactions">Review groceries and mark a received credit</Link>
    </Panel>
  );
}

export function GroceryAction({ t }: { t: TxnRow }) {
  const { data: g } = useGroceries();
  const write = useWrite<GroceryChoice>(path, [["transactions"]]);
  if (!g?.advances) return null;
  const advance = g.advances.includes(t.txn_id);
  const excluded = g.personal.includes(t.txn_id);
  const repaid = g.repayments.includes(t.txn_id);
  const unmatched = g.unmatched.includes(t.txn_id);
  const credit = g.candidates.includes(t.txn_id);
  if (!(advance || excluded || repaid || unmatched || credit)) return null;
  const label = advance ? "Owed by parents · Make personal" : excluded ? "Personal · Reclaim from parents"
    : repaid ? "Groceries repaid · Undo" : unmatched ? "Clear unmatched repayment" : `Parents repaid ${inr(t.amount_paise)}`;
  const choice = excluded || repaid || unmatched ? "clear" : advance ? "personal" : "repaid";
  return (
    <div>
      <button className={pillClass} type="button" disabled={write.isPending} onClick={() => write.submit({ txn_id: t.txn_id, amount_paise: t.amount_paise, choice })}>
        {label}
      </button>
      {write.error && <p role="alert">{write.error.message}</p>}
    </div>
  );
}
