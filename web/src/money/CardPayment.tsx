import { useState } from "react";

import { Panel, pillClass } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import type { CardPaymentOut } from "@/services/generated";
import { cn } from "@/utils/cn";
import { formatPaiseFixed } from "@/utils/money";
import { useCardPayment } from "./api";

/** A bill paid through an app that names no card: "₹4,997 went to CRED Club on 24 Dec. Which card was it for?" The closest bill comes first. */
export function CardPaymentAsk({ q, onUndo }: { q: CardPaymentOut; onUndo: () => void }) {
  const answer = useCardPayment();
  const [others, setOthers] = useState(false);
  const [closest, ...rest] = q.cards;
  const send = (card_id: string | null, said: string) =>
    answer.submit({ txn_id: q.txn_id, card_id }, () => toast(said, { action: { label: "Undo", onClick: onUndo } }));
  const pick = (c: CardPaymentOut["cards"][number]) => (
    <button
      key={c.card_id}
      type="button"
      className={cn(pillClass, "h-auto min-h-11 flex-wrap justify-start gap-x-2 gap-y-0 py-2 text-left")}
      disabled={answer.isPending}
      onClick={() => send(c.card_id, `Taken off ${c.name}`)}
    >
      <span>
        {c.name}
        {c.last_4_digits && ` · •• ${c.last_4_digits}`}
      </span>
      <span className="font-mono tabular-nums text-muted-foreground">{c.to_pay_paise > 0 ? `${formatPaiseFixed(c.to_pay_paise)} to pay` : "nothing to pay"}</span>
    </button>
  );
  return (
    <Panel as="article" id={`card-payment-${q.txn_id}`} className="surface-enter flex flex-col gap-3">
      <p className="m-0 text-body-md">{q.text}</p>
      {closest && (
        <div className="flex flex-col items-start gap-2">
          <p className="m-0 text-body-sm text-muted-foreground">Closest bill</p>
          {pick(closest)}
        </div>
      )}
      {others ? (
        <div className="flex flex-wrap gap-2">
          {rest.map(pick)}
          <button type="button" className={cn(pillClass, "min-h-11")} disabled={answer.isPending} onClick={() => send(null, "Left your cards alone")}>
            Not one of my cards
          </button>
        </div>
      ) : (
        <button type="button" className={cn(pillClass, "min-h-11 self-start")} onClick={() => setOthers(true)}>
          Something else
        </button>
      )}
      {answer.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {answer.error.message}
        </p>
      )}
    </Panel>
  );
}
