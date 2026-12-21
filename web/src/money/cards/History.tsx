import { ConfirmButton } from "@/components/ui/confirm-button";
import { Panel, SectionHead } from "@/components/ui/panel";
import { formatPaiseFixed } from "@/utils/money";
import { instant } from "@/money/format";
import { useDeleteFigure, useHistory, useResetCard } from "./api";

/**
 * A card's figures, newest first: when each was read and the outstanding it gave. Deleting one asks
 * first; the server refuses the card's only figure, its starting one and the base of this period's
 * spending (S2-R34), and its message is shown as it is.
 */
export function History({ cardId }: { cardId: string }) {
  const history = useHistory(cardId);
  const del = useDeleteFigure();
  const reset = useResetCard();
  const rows = history.data?.histories ?? [];
  return (
    <section aria-labelledby="history-h" className="flex flex-col gap-3">
      <SectionHead id="history-h" title="History" note={rows.length === 1 ? "1 figure" : `${rows.length} figures`} />
      <Panel as="div" className="flex flex-col gap-3">
        {history.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {history.error.message}
          </p>
        )}
        {history.data && rows.length === 0 && <p className="m-0 text-body-md text-muted-foreground">No figures yet.</p>}
        {rows.length > 0 && (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {rows.map((h) => (
              <li key={h.transaction_id} className="flex items-center justify-between gap-3 py-2.5">
                <span className="text-body-md text-muted-foreground">{instant(h.timestamp)}</span>
                <span className="ml-auto font-mono text-metric-md tabular-nums text-foreground">{formatPaiseFixed(h.total_due_input_paise)}</span>
                <ConfirmButton
                  size="sm"
                  disabled={del.isPending}
                  confirmLabel="Delete this figure?"
                  onConfirm={() => del.submit({ card_id: cardId, transaction_id: h.transaction_id })}
                >
                  Delete
                </ConfirmButton>
              </li>
            ))}
          </ul>
        )}
        {del.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {del.error.message}
          </p>
        )}
        {rows.length > 0 && (
          <div className="flex flex-col gap-2">
            <ConfirmButton
              size="sm"
              className="self-start"
              disabled={reset.isPending}
              confirmLabel="Clear all figures? This can't be undone"
              onConfirm={() => reset.submit({ card_id: cardId })}
            >
              Clear history
            </ConfirmButton>
            {reset.error && (
              <p role="alert" className="m-0 text-body-sm text-accent-red">
                {reset.error.message}
              </p>
            )}
          </div>
        )}
      </Panel>
    </section>
  );
}
