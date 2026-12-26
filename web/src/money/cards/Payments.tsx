import { Button } from "@/components/ui/button";
import { Panel, SectionHead } from "@/components/ui/panel";
import type { TakenOff } from "@/services/generated";
import { useClearCardPayment } from "@/money/api";
import { shortDate } from "@/money/format";
import { formatPaiseFixed } from "@/utils/money";

/** The payments since the card's figures were read, already off what it owes. One the person placed here can be taken back. */
export function Payments({ payments }: { payments: TakenOff[] }) {
  const clear = useClearCardPayment();
  if (payments.length === 0) return null;
  return (
    <section aria-labelledby="payments-h" className="flex flex-col gap-3">
      <SectionHead id="payments-h" title="Paid since the last figures" note="already off what is owed" />
      <Panel as="div" className="flex flex-col gap-3">
        <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
          {payments.map((p) => (
            <li key={p.txn_id} className="flex flex-wrap items-center gap-x-3 gap-y-2 py-2.5">
              <div className="flex min-w-40 flex-1 flex-col">
                <span className="text-body-md text-foreground">{shortDate(p.on)}</span>
                <span className="text-body-sm text-muted-foreground">{p.paid_from ? `From ${p.paid_from}` : "The card's bank reported it"}</span>
              </div>
              <span className="font-mono text-metric-md tabular-nums text-foreground">{formatPaiseFixed(p.amount_paise)}</span>
              {p.paid_from && (
                <Button size="sm" variant="secondary" className="min-h-11" disabled={clear.isPending} onClick={() => clear.submit({ txn_id: p.txn_id })}>
                  Not this card
                </Button>
              )}
            </li>
          ))}
        </ul>
        {clear.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {clear.error.message}
          </p>
        )}
      </Panel>
    </section>
  );
}
