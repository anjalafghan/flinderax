import { ChevronDown } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";

import { Panel, SectionHead } from "@/components/ui/panel";
import type { Plan, TxnRow } from "@/services/generated";
import { CardMath } from "../cards/CardMath";
import { dayRange, inr, shortDate } from "../format";
import { useTxns } from "../transactions/api";

const summary = "flex min-h-11 list-none cursor-pointer items-center gap-2 py-2 text-body-md [&::-webkit-details-marker]:hidden";

function Payments({ rows }: { rows: TxnRow[] }) {
  return rows.map((t) => (
    <div key={t.txn_id} className="flex items-baseline justify-between gap-3 border-t border-separator py-2 text-body-sm">
      <span className="min-w-0 break-words">
        {t.merchant || t.note || t.category.replaceAll("_", " ")}
        <span className="block text-muted-foreground">
          {shortDate(t.occurred_on)}{(t.merchant || t.note) && ` · ${t.category.replaceAll("_", " ")}`}
        </span>
      </span>
      <span className="shrink-0">{t.direction === "credit" && "−"}{inr(t.amount_paise)}</span>
    </div>
  ));
}

function SpendingRows({ plan }: { plan: Plan }) {
  const start = plan.period.start.slice(0, 7);
  const end = plan.today.slice(0, 7);
  const first = useTxns(start);
  const last = useTxns(end);
  if (first.isError || last.isError) return <p role="alert">Couldn’t load payments. Open transactions to try again.</p>;
  if (!first.data || !last.data) return <p>Loading payments…</p>;
  const rows = (start === end ? first.data : [...first.data, ...last.data]).filter(
    (t) => t.occurred_on >= plan.period.start && t.occurred_on <= plan.today
  );
  const saved = rows.filter((t) => t.savings_funded);
  return (
    <>
      {plan.cards?.map((card) => {
        const charges = rows.filter((t) => t.card_id === card.card_id && (t.direction === "debit" || t.category === "refund"));
        if (!charges.length && !card.spent_this_period_paise && !card.evidence?.outstanding_paise) return null;
        return (
          <details className="group" key={card.card_id}>
            <summary className={summary}>
              <span className="min-w-0 flex-1 break-words">
                {card.name}
                <span className="block text-body-sm text-muted-foreground">
                  {charges.length ? "Spent after refunds" : card.spent_this_period_paise === null ? "No spending records" : "Estimated spending"}
                </span>
              </span>
              <strong>{card.spent_this_period_paise === null ? "—" : inr(card.spent_this_period_paise)}</strong>
              <ChevronDown aria-hidden size={16} className="group-open:rotate-180" />
            </summary>
            <CardMath card={card} />
            <Link className="flex min-h-11 items-center text-body-md font-semibold" to={"/money/cards/" + card.card_id}>Check card details ↗</Link>
            <Payments rows={charges} />
          </details>
        );
      })}
      {saved.length > 0 && (
        <details className="group">
          <summary className={summary}>
            <span className="flex-1">Paid from savings<span className="block text-body-sm text-muted-foreground">Outside your personal budget</span></span>
            <strong>{inr(saved.reduce((sum, t) => sum + t.amount_paise, 0))}</strong>
            <ChevronDown aria-hidden size={16} className="group-open:rotate-180" />
          </summary>
          <Payments rows={saved} />
        </details>
      )}
    </>
  );
}

// Keep the hash target present. Fetch the monthly ledgers only near the spending section.
export function Evidence({ plan }: { plan: Plan }) {
  const anchor = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    if (near || !anchor.current) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) setNear(true);
    }, { rootMargin: "240px" });
    observer.observe(anchor.current);
    return () => observer.disconnect();
  }, [near]);
  return (
    <Panel id="payment-check" aria-labelledby="spending-h" className="scroll-mt-24 tabular-nums">
      <SectionHead id="spending-h" title="Spending" note={dayRange(plan.period.start, plan.today)} />
      <div ref={anchor} className="mt-2 divide-y divide-separator">
        {near && <SpendingRows plan={plan} />}
        <Link className="flex min-h-11 items-center text-body-md font-semibold" to="/money/transactions">All transactions ↗</Link>
      </div>
    </Panel>
  );
}
