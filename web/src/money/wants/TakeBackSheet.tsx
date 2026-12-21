import { useEffect, useState } from "react";

import { Label } from "@/components/ui/label";
import { paiseToInput } from "@/utils/money";
import { MoneyInput } from "@/components/ui/money-input";
import { pillClass } from "@/components/ui/panel";
import type { EnvelopeOut } from "@/services/generated";
import { inr } from "../format";
import { useTakeBack, useTakeBackPreview } from "./api";
import { Sheet } from "./Sheet";

/** What was typed, once it has stood still for a moment: one preview per amount, not per key. */
function useSettled(value: string, ms = 250): string {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setSettled(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return settled;
}

/**
 * Taking money back out of an envelope. The amount goes to the server as typed; its preview says
 * what it does ("Take ₹2,000 from Want B? Want B is ready in March, not February.") and the bank
 * move to make. Confirming sends the saved figure the preview was worked out on, so a change in
 * between (another tab, the month's move) answers 409 instead of applying other numbers.
 */
export function TakeBackSheet({ envelope, onClose, suggested }: { envelope: EnvelopeOut; onClose: () => void; suggested?: number }) {
  const [amount, setAmount] = useState(suggested ? paiseToInput(Math.min(suggested, envelope.saved_paise)) : "");
  const settled = useSettled(amount);
  const preview = useTakeBackPreview(envelope.id, settled);
  const write = useTakeBack();
  const p = preview.data;
  // Only a preview of exactly what is typed now may be confirmed.
  const ready = p !== undefined && settled === amount && amount.trim() !== "" && !write.isPending;
  const confirm = (to_spending: boolean) =>
    p && write.submit({ goal_id: envelope.id, amount, to_spending, expect_saved_paise: p.saved_now_paise }, onClose);
  return (
    <Sheet title={`Take back from ${envelope.name}`} onClose={onClose}>
      <p className="m-0 font-mono text-body-sm tabular-nums text-muted-foreground">
        {inr(envelope.saved_paise)} in {envelope.name}
      </p>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="take-back-amount">How much</Label>
        <MoneyInput id="take-back-amount" value={amount} onChange={(e) => setAmount(e.target.value)} />
      </div>
      {preview.error && settled === amount && <p className="m-0 text-body-sm text-accent-red">{preview.error.message}</p>}
      {p && settled === amount && (
        <div className="flex flex-col gap-2 rounded-card border border-separator bg-raised p-3">
          <p className="m-0 text-body-md text-foreground">{p.text}</p>
          <p className="m-0 font-mono text-label-sm tabular-nums text-muted-foreground">
            Move {inr(p.amount_paise)} from {p.from_account} to {p.to_account}
          </p>
        </div>
      )}
      <div className="flex flex-col gap-2">
        <button type="button" className={pillClass} disabled={!ready} onClick={() => confirm(true)}>
          Take it back to spend
        </button>
        {suggested ? (
          <p className="text-body-sm text-muted-foreground">
            After the transfer, confirm it in Money. Joy will then update what you can spend.
          </p>
        ) : (
          <>
            <button type="button" className={pillClass} disabled={!ready} onClick={() => confirm(false)}>
              Leave it in savings
            </button>
            <p className="m-0 text-body-sm text-muted-foreground">
              Leaving it in savings is final: the money stays in {p?.from_account ?? "savings"} as savings and can't be undone or put back
              into {envelope.name}.
            </p>
          </>
        )}
      </div>
      {write.error && <p className="m-0 text-body-sm text-accent-red">{write.error.message}</p>}
    </Sheet>
  );
}
