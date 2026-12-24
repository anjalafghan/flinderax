import { CardsSkeleton } from "@/components/ui/skeleton";
import { CardMath } from "@/money/cards/CardMath";
import { useState } from "react";
import { useNavigate, useParams } from "react-router-dom";

import { ConfirmButton } from "@/components/ui/confirm-button";

import { Kpi, BackLink, Panel, pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { formatPaiseFixed } from "@/utils/money";
import { CardForm } from "@/money/cards/CardForm";
import { Emis } from "@/money/cards/Emis";
import { Payments } from "@/money/cards/Payments";
import { Pending } from "@/money/cards/Pending";
import { History } from "@/money/cards/History";
import { SnapshotForm } from "@/money/cards/SnapshotForm";
import { readWhen, useBreakdown, useCard, useDeleteCard, useHistory } from "@/money/cards/api";
import { LimitUsed } from "@/money/cards/LimitUsed";

/**
 * One card: what it owes (its latest outstanding less the payments since), the statement due and what is not yet billed as
 * the plan has them, when its figure was read; then today's figures and the history.
 */
export default function CardDetailPage() {
  const { id = "" } = useParams();
  const card = useCard(id);
  const breakdown = useBreakdown(id);
  const history = useHistory(id);
  const b = breakdown.data;
  const navigate = useNavigate();
  const del = useDeleteCard();
  const [editing, setEditing] = useState(false);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <BackLink to="/money/cards">Cards</BackLink>
      {card.error && <Panel role="alert">{card.error.message}</Panel>}
      {card.isPending && <CardsSkeleton label="Loading the card" />}
      {card.data && (
        <>
          <Panel className="flex flex-col gap-4" aria-labelledby="card-h" style={{ viewTransitionName: `card-${id}` }}>
            <header className="flex flex-col gap-1">
              <h1 id="card-h" className="m-0 text-section-title text-foreground">
                {card.data.card_name}
              </h1>
              <p className="m-0 text-body-sm text-muted-foreground">
                {card.data.card_bank}
                {card.data.last_4_digits && ` · •• ${card.data.last_4_digits}`}
              </p>
            </header>
            <div className="flex flex-wrap gap-2">
              <button type="button" className={cn(pillClass, "min-h-11 px-4")} onClick={() => setEditing((v) => !v)} aria-expanded={editing}>
                Edit card
              </button>
            </div>
            {del.error && (
              <p role="alert" className="m-0 text-body-sm text-accent-red">
                {del.error.message}
              </p>
            )}
            <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
              <Kpi label="Owed" value={formatPaiseFixed(card.data.last_total_due_paise)} />
              <Kpi label={b?.evidence?.projected_due ? "Projected due":"Statement due"} value={b ? formatPaiseFixed(b.due_now_paise) : "…"} />
              <Kpi label={b?.evidence?"Next estimate":"Not yet billed"} value={b ? formatPaiseFixed(b.next_bill_est_paise) : "…"} />
              <Kpi label="Read" value={b?.snapshot_at ? readWhen(b.snapshot_at) : "never"} />
            </div>
            {b?.evidence && <CardMath card={b}/>}
            <LimitUsed owedPaise={card.data.last_total_due_paise} limitPaise={card.data.credit_limit_paise} />
          </Panel>
          {editing && (
            <>
              <CardForm card={card.data} onDone={() => setEditing(false)} />
              <div className="flex justify-end">
                <ConfirmButton
                  disabled={del.isPending}
                  confirmLabel="Delete this card? Its EMIs, figures and charges go too. End or move the payments it pays first."
                  onConfirm={() => del.submit({ card_id: id }, () => navigate("/money/cards"))}
                >
                  Delete card
                </ConfirmButton>
              </div>
            </>
          )}
          {b && <Payments payments={b.payments ?? []} />}
          {history.data && <SnapshotForm cardId={id} isFirst={history.data.histories.length === 0} />}
          {b && <Emis cardId={id} emis={b.emis ?? []} />}
          {b && <Pending cardId={id} charges={b.pending_charges ?? []} stalePaise={b.stale_pending_paise ?? 0} />}
          <History cardId={id} />
        </>
      )}
    </main>
  );
}
