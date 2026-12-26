import { useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { Labelled } from "@/components/ui/labelled";
import { pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { Sheet } from "@/components/ui/sheet";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { OtherActions } from "@/components/ui/unsaved";
import { useTyped } from "@/hooks/useTyped";
import type { EmiRow } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useBreakdown, useCard, useDeleteCard, useHistory } from "./api";
import { CardForm } from "./CardForm";
import { EmiForm, Emis } from "./Emis";
import { Pending, PendingForm } from "./Pending";
import { SnapshotForm } from "./SnapshotForm";

type Named = { card_id: string; card_name: string };
type Open = { card: string } & ({ what: "figures" | "emi" | "charge" | "edit" } | { what: "row"; emi: EmiRow });

const ACTIONS = [
  { what: "figures", label: "Type in figures" },
  { what: "emi", label: "Add an EMI" },
  { what: "charge", label: "Add a charge" },
  { what: "edit", label: "Edit card" },
] as const;

/**
 * What can be done with the front card: its figures, a new EMI or charge, its settings, each in a sheet
 * with a "Which card" field set to that card; then its EMIs and charges as they stand.
 */
export function CardActions({ front, cards }: { front: Named; cards: Named[] }) {
  const [open, setOpen] = useState<Open | null>(null);
  const b = useBreakdown(front.card_id).data;
  return (
    <>
      <div role="group" aria-label={`${front.card_name} actions`} className="grid grid-cols-2 gap-2 md:flex md:flex-wrap">
        {ACTIONS.map((a) => (
          <button key={a.what} type="button" aria-haspopup="dialog" className={cn(pillClass, "min-h-11 px-4")} onClick={() => setOpen({ what: a.what, card: front.card_id })}>
            {a.label}
          </button>
        ))}
      </div>
      {b && <Emis emis={b.emis ?? []} onOpen={(emi) => setOpen({ what: "row", emi, card: front.card_id })} />}
      {b && <Pending charges={b.pending_charges ?? []} stalePaise={b.stale_pending_paise ?? 0} />}
      {open && <CardSheet open={open} cards={cards} onCard={(card) => setOpen({ ...open, card })} onClose={() => setOpen(null)} />}
    </>
  );
}

function CardSheet({ open, cards, onCard, onClose }: { open: Open; cards: Named[]; onCard: (id: string) => void; onClose: () => void }) {
  const which =
    open.what === "row" ? null : (
      <Labelled id="which-card" label="Which card">
        {(p) => (
          <Select {...p} value={open.card} onChange={(e) => onCard(e.target.value)}>
            {cards.map((c) => (
              <option key={c.card_id} value={c.card_id}>
                {c.card_name}
              </option>
            ))}
          </Select>
        )}
      </Labelled>
    );
  const title = open.what === "row" ? open.emi.label : ACTIONS.find((a) => a.what === open.what)!.label;
  return (
    <Sheet title={title} onClose={onClose}>
      {open.what === "figures" && <Figures cardId={open.card} onDone={onClose} which={which} />}
      {open.what === "emi" && <EmiForm cardId={open.card} onDone={onClose} which={which} />}
      {open.what === "row" && <EmiForm cardId={open.card} emi={open.emi} onDone={onClose} />}
      {open.what === "charge" && <PendingForm cardId={open.card} onDone={onClose} which={which} />}
      {open.what === "edit" && <Settings key={open.card} cardId={open.card} onDone={onClose} which={which} />}
    </Sheet>
  );
}

function Figures({ cardId, onDone, which }: { cardId: string; onDone: () => void; which: React.ReactNode }) {
  const history = useHistory(cardId);
  return (
    <>
      <SnapshotForm cardId={cardId} isFirst={history.data && history.data.histories.length === 0} onDone={onDone} which={which} />
      {history.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{history.error.message}</p>}
    </>
  );
}

/** The card's settings, and deleting it last and apart. */
function Settings({ cardId, onDone, which }: { cardId: string; onDone: () => void; which: React.ReactNode }) {
  const card = useCard(cardId);
  const del = useDeleteCard();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const { typed, watch } = useTyped();
  if (!card.data) return card.error ? <p role="alert">{card.error.message}</p> : <CardsSkeleton label="Loading the card" rows={[4]} />;
  return (
    <>
      <div {...watch}>
        <CardForm card={card.data} onDone={onDone} which={which} />
      </div>
      <OtherActions waiting={typed}>
        <ConfirmButton
          disabled={del.isPending}
          className="h-auto min-h-11 whitespace-normal py-2 text-left"
          confirmLabel="Delete this card? Its EMIs, figures and charges go too. End or move the payments it pays first."
          onConfirm={() =>
            del.submit({ card_id: cardId }, () => {
              onDone();
              // Its own page has nothing left to show.
              if (pathname !== "/money/cards") navigate("/money/cards", { replace: true });
            })
          }
        >
          Delete card
        </ConfirmButton>
        {del.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {del.error.message}
          </p>
        )}
      </OtherActions>
    </>
  );
}
