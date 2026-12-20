import { CardMath } from "../cards/CardMath";
import { Link } from "react-router-dom";
import type { Plan } from "@/services/generated";
import { useTxns } from "../transactions/api";
import { inr, shortDate } from "../format";

// Compare independent evidence. Never add the bank's outstanding balance to its transaction rows.
export function Evidence({ plan }: { plan: Plan }) {
  const start = plan.period.start.slice(0, 7),
    end = plan.today.slice(0, 7);
  const first = useTxns(start),
    last = useTxns(end);
  if (first.isError || last.isError) return <p role="alert">Couldn’t verify the payment list.</p>;
  if (!first.data || !last.data) return <p>Checking payments…</p>;
  const rows = (start === end ? first.data : [...first.data, ...last.data]).filter(
    (t) => t.occurred_on >= plan.period.start && t.occurred_on <= plan.today
  );
  const saved = rows.filter((t) => t.savings_funded);
  const cards = plan.cards
    .map((card) => {
      const debits = rows.filter((t) => t.card_id === card.card_id && (t.direction === "debit" || t.category === "refund"));

      return { card, debits };
    })
    .filter((c) => c.debits.length || c.card.spent_this_period_paise || c.card.evidence?.outstanding_paise);
  return (
    <section className="joy-block" id="payment-check">
      <h2>
        Payment check{" "}
        <span>
          {shortDate(plan.period.start)} – {shortDate(plan.today)}
        </span>
      </h2>
      <p>
        {rows.length} ledger entries · {saved.length} funded from savings
      </p>
      {saved.length > 0 && (
        <details>
          <summary>{inr(saved.reduce((sum, t) => sum + t.amount_paise, 0))} excluded from Myself</summary>
          {saved.map((t) => (
            <div key={t.txn_id} className="joy-line">
              <span>
                {shortDate(t.occurred_on)} · {t.note || t.category}
              </span>
              <b>
                {t.direction === "credit" ? "−" : ""}
                {inr(t.amount_paise)}
              </b>
            </div>
          ))}
        </details>
      )}
      {cards.map(({ card, debits }) => (
        <details key={card.card_id} open={Boolean(card.to_move_paise || card.evidence?.installment_paise)}>
          <summary>
            {card.name} · {card.spent_this_period_paise === null ? "Untracked" : inr(card.spent_this_period_paise) + " this period"}
          </summary>
          <CardMath card={card} />
          {debits.map((t) => (
            <div key={t.txn_id} className="joy-line">
              <span>
                {shortDate(t.occurred_on)} · {t.merchant && t.merchant + " · "}
                {t.category.replaceAll("_", " ")}
              </span>
              <b>
                {t.direction === "credit" ? "−" : ""}
                {inr(t.amount_paise)}
              </b>
            </div>
          ))}
          <Link to={"/money/cards/" + card.card_id}>Check card ↗</Link>
        </details>
      ))}
      <Link className="joy-line" to="/money/transactions">
        All transactions ↗
      </Link>
    </section>
  );
}
