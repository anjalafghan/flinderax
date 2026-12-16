import { useParams } from "react-router-dom";

import { Kpi, Panel, PillLink } from "@/components/ui/panel";
import { formatPaiseFixed } from "@/utils/money";
import { CardSettings } from "@/money/cards/CardForm";
import { History } from "@/money/cards/History";
import { Pending } from "@/money/cards/Pending";
import { SnapshotForm } from "@/money/cards/SnapshotForm";
import { readWhen, useBreakdown, useCard, useHistory } from "@/money/cards/api";
import { LimitUsed } from "@/money/cards/LimitUsed";

/**
 * One card: what it owes (its latest outstanding), the statement due and what is not yet billed as
 * the plan has them, when its figure was read; its settings (and Delete card); then today's figures
 * and the history.
 */
export default function CardDetailPage() {
  const { id = "" } = useParams();
  const card = useCard(id);
  const breakdown = useBreakdown(id);
  const history = useHistory(id);
  const b = breakdown.data;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <div>
        <PillLink to="/money/cards">All cards</PillLink>
      </div>
      {card.error && <Panel role="alert">{card.error.message}</Panel>}
      {card.data && (
        <>
          <Panel className="surface-enter flex flex-col gap-4" aria-labelledby="card-h">
            <header className="flex flex-col gap-1">
              <h1 id="card-h" className="m-0 text-section-title text-foreground">
                {card.data.card_name}
              </h1>
              <p className="m-0 text-body-sm text-muted-foreground">
                {card.data.card_bank}
                {card.data.last_4_digits && ` · •• ${card.data.last_4_digits}`}
              </p>
            </header>
            <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
              <Kpi label="Owed" value={formatPaiseFixed(card.data.last_total_due_paise)} />
              <Kpi label="Statement due" value={b ? formatPaiseFixed(b.due_now_paise) : "…"} />
              <Kpi label="Not yet billed" value={b ? formatPaiseFixed(b.next_bill_est_paise) : "…"} />
              <Kpi label="Read" value={b?.snapshot_at ? readWhen(b.snapshot_at) : "never"} />
            </div>
            <LimitUsed owedPaise={card.data.last_total_due_paise} limitPaise={card.data.credit_limit_paise} />
          </Panel>
          <CardSettings key={card.data.card_id} card={card.data} />
          {b?.pending_charges && <Pending cardId={id} charges={b.pending_charges} stalePaise={b.stale_pending_paise} />}
          {history.data && <SnapshotForm cardId={id} isFirst={history.data.histories.length === 0} />}
          <History cardId={id} />
        </>
      )}
    </main>
  );
}
