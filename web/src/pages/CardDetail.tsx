import { CardsSkeleton } from "@/components/ui/skeleton";
import { CardMath } from "@/money/cards/CardMath";
import { useParams } from "react-router-dom";

import { Kpi, BackLink, Panel } from "@/components/ui/panel";
import { formatPaiseFixed } from "@/utils/money";
import { Payments } from "@/money/cards/Payments";
import { CardActions } from "@/money/cards/CardActions";
import { History } from "@/money/cards/History";
import { readWhen, useBreakdown, useCard, useCards } from "@/money/cards/api";
import { LimitUsed } from "@/money/cards/LimitUsed";

/**
 * One card: what it owes (its latest outstanding less the payments since), the statement due and what is not yet billed as
 * the plan has them, when its figure was read; then what can be done with it, and its history.
 */
export default function CardDetailPage() {
  const { id = "" } = useParams();
  const card = useCard(id);
  const breakdown = useBreakdown(id);
  const cards = useCards();
  const b = breakdown.data;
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
            <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
              <Kpi label="Owed" value={formatPaiseFixed(card.data.last_total_due_paise)} />
              <Kpi label={b?.evidence?.projected_due ? "Projected due":"Statement due"} value={b ? formatPaiseFixed(b.due_now_paise) : "…"} />
              <Kpi label={b?.evidence?"Next estimate":"Not yet billed"} value={b ? formatPaiseFixed(b.next_bill_est_paise) : "…"} />
              <Kpi label="Read" value={b?.snapshot_at ? readWhen(b.snapshot_at) : "never"} />
            </div>
            {b?.evidence && <CardMath card={b}/>}
            <LimitUsed owedPaise={card.data.last_total_due_paise} limitPaise={card.data.credit_limit_paise} />
          </Panel>
          <CardActions front={card.data} cards={cards.data?.cards ?? [card.data]} />
          {b && <Payments payments={b.payments ?? []} />}
          <History cardId={id} />
        </>
      )}
    </main>
  );
}
