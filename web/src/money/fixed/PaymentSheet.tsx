import { useState } from "react";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { pillClass } from "@/components/ui/panel";
import { Retry } from "@/components/ui/retry";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { toast } from "@/components/ui/toast";
import { OtherActions } from "@/components/ui/unsaved";
import { useTyped } from "@/hooks/useTyped";
import type { CommitmentOut, EmiRow } from "@/services/generated";
import { useBreakdown } from "../cards/api";
import { EmiForm } from "../cards/Emis";
import { monthAndYear } from "../format";
import { useDeleteCommitment, usePutOff, usePutOffUndo } from "./api";
import { PaymentForm } from "./PaymentForm";

type Props = { payment: CommitmentOut; onDone: () => void };

/** A card EMI shares its id with the fixed payment. Edit only the original, never its mirror. */
function CardPayment({ cardId, id, onDone }: { cardId: string; id: string; onDone: () => void }) {
  const details = useBreakdown(cardId);
  const [opened, setOpened] = useState<EmiRow>();
  const emi = opened ?? details.data?.emis.find((e) => e.emi_id === id);
  if (emi && !opened) setOpened(emi);
  if (emi) return <EmiForm cardId={cardId} emi={emi} onDone={onDone} />;
  if (details.isPending) return <CardsSkeleton label="Loading the EMI" rows={[4]} />;
  return <Retry message="Couldn't find this EMI on the card." onRetry={() => void details.refetch()} />;
}

/** Contents of the same sheet whether opened from Budget or from Add. */
export function PaymentSheet({ payment, onDone }: Props) {
  const putOff = usePutOff();
  const undo = usePutOffUndo();
  const del = useDeleteCommitment();
  const { typed, watch } = useTyped();
  const id = payment.commitment_id;
  if (payment.emi) {
    return payment.card_id
      ? <CardPayment cardId={payment.card_id} id={id} onDone={onDone} />
      : <p role="alert">This EMI has no card to edit.</p>;
  }
  const canPutOff = payment.active && payment.frequency !== "yearly" && payment.every_months > 1;
  const busy = putOff.isPending || del.isPending;
  const failed = putOff.error ?? del.error;
  return (
    <>
      <div {...watch}>
        <PaymentForm payment={payment} onDone={onDone} />
      </div>
      <OtherActions waiting={typed}>
      {canPutOff && (
        <button type="button" className={pillClass} disabled={busy} onClick={() => {
          del.reset();
          putOff.submit({ id }, (out) => {
            toast(`${payment.label} put off to ${monthAndYear(out.first_month)}`, {
              action: { label: "Undo", onClick: () => undo.submit({ id }) },
            });
            onDone();
          });
        }}>
          Put off a month
        </button>
      )}
      {failed && <p role="alert" className="m-0 text-body-sm text-accent-red">{failed.message}</p>}
        <ConfirmButton confirmLabel="Tap again to delete" disabled={busy} onConfirm={() => {
          putOff.reset();
          del.submit({ id }, () => {
            toast.success(`${payment.label} deleted`);
            onDone();
          });
        }}>
          Delete
        </ConfirmButton>
      </OtherActions>
    </>
  );
}
