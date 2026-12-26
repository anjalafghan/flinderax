import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState } from "react";
import { Link } from "react-router-dom";

import { Panel, pillClass } from "@/components/ui/panel";
import { Sheet } from "@/components/ui/sheet";
import type { CardListItem, CardOut } from "@/services/generated";
import { cn } from "@/utils/cn";
import { formatPaiseFixed } from "@/utils/money";
import { usePlan } from "@/money/api";
import { inr, shortDate } from "@/money/format";
import { delta, useCards } from "@/money/cards/api";
import { CardCarousel } from "@/money/cards/carousel/CardCarousel";
import { CardActions } from "@/money/cards/CardActions";
import { CardForm } from "@/money/cards/CardForm";
import { LimitUsed } from "@/money/cards/LimitUsed";

function CardRow({ card, bill }: { card: CardListItem; bill?: CardOut }) {
  return (
    <Panel as="li" className="flex flex-col gap-3" style={{ viewTransitionName: `card-${card.card_id}` }}>
      <Link to={`/money/cards/${card.card_id}`} viewTransition className="flex min-h-11 flex-wrap items-center justify-between gap-x-4 gap-y-1 text-foreground no-underline hover:underline">
        <span className="text-card-title">{card.card_name}</span>
        <span className="text-body-sm text-muted-foreground">
          {card.card_bank}
          {card.last_4_digits && ` · •• ${card.last_4_digits}`}
        </span>
      </Link>
      <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <p className="m-0 font-mono text-metric-md tabular-nums text-foreground">Owed {formatPaiseFixed(card.last_total_due_paise)}</p>
        {card.last_delta_paise !== 0 && (
          <span className="font-mono text-body-sm tabular-nums text-muted-foreground">{delta(card.last_delta_paise)} since the last figure</span>
        )}
      </div>
      {bill?.due_date && bill.due_now_paise > 0 && (
        <p className="m-0 text-body-md text-foreground">
          Pay <span className="font-mono tabular-nums">{inr(bill.due_now_paise)}</span> by {shortDate(bill.due_date)}
        </p>
      )}
      <LimitUsed owedPaise={card.last_total_due_paise} limitPaise={card.credit_limit_paise} />
    </Panel>
  );
}

/** Cards: the cards themselves in a carousel, the bill to pay first in front; under it the front card's figures, then the others'. Each card with what it owes (its latest outstanding less the payments since), its change and its limit used. */
export default function CardsPage() {
  const cards = useCards();
  const list = cards.data?.cards ?? [];
  const [adding, setAdding] = useState(false);
  const { data: plan } = usePlan();
  const bills = new Map(plan?.cards?.map((c) => [c.card_id, c]));
  // No bill sorts after every date.
  const due = (id: string) => (bills.get(id)?.due_now_paise ? (bills.get(id)?.due_date ?? "9999") : "9999");
  const ordered = [...list].sort((a, b) => due(a.card_id).localeCompare(due(b.card_id)));
  const [picked, setPicked] = useState<string | null>(null);
  const front = Math.max(0, ordered.findIndex((c) => c.card_id === picked));
  const rows = [...ordered.slice(front, front + 1), ...ordered.filter((_, i) => i !== front)];
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <header className="flex flex-col gap-1">
        <h1 className="m-0 text-page-title text-foreground">Cards</h1>
        {cards.data && list.length > 0 && <p className="m-0 font-mono text-body-md tabular-nums text-muted-foreground">{formatPaiseFixed(cards.data.total_due_paise)} due across your cards</p>}
        <div className="mt-2">
          <button type="button" aria-haspopup="dialog" className={cn(pillClass, "min-h-11 px-5")} onClick={() => setAdding(true)}>
            Add a card
          </button>
        </div>
      </header>
      {adding && (
        <Sheet title="Add a card" onClose={() => setAdding(false)}>
          <CardForm onDone={() => setAdding(false)} />
        </Sheet>
      )}
      {cards.error && <Panel role="alert">{cards.error.message}</Panel>}
      {cards.isPending && <CardsSkeleton label="Loading cards" rows={[2, 2]} />}
      {cards.data && list.length === 0 && (
        <Panel>
          <p className="m-0 text-body-md text-muted-foreground">No cards yet.</p>
        </Panel>
      )}
      {list.length > 0 && <CardCarousel key={ordered.map((c) => c.card_id).join()} cards={ordered} front={front} onFront={(i) => setPicked(ordered[i]!.card_id)} />}
      {ordered[front] && <CardActions front={ordered[front]} cards={ordered} />}
      {list.length > 0 && (
        <ul className="m-0 grid list-none gap-3 p-0 md:grid-cols-2">
          {rows.map((c) => (
            <CardRow key={c.card_id} card={c} bill={bills.get(c.card_id)} />
          ))}
        </ul>
      )}
    </main>
  );
}
