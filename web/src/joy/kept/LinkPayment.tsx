import { useQuery } from "@tanstack/react-query";
import { get, post } from "../api";
import { keptKey } from "./api";
import { useAction } from "./useAction";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { inr, shortDate } from "@/money/format";

export interface LinkedTxn {
  txn_id: string;
  merchant: string;
  amount_paise: number;
  day: string;
}

/**
 * "Which payment was this?": your own bank debits around the day of the date. Linking makes them
 * the date's real cost (an advance and the dinner add up) and stops the app guessing a match from
 * day and amount.
 */
export function LinkPayment({
  historyId,
  linked,
  onDone,
}: {
  historyId: number;
  linked: LinkedTxn[];
  onDone: () => void;
}) {
  const { busy, err, act } = useAction();
  const q = useQuery({
    queryKey: [...keptKey, historyId, "candidates"],
    queryFn: () => get<{ candidates: LinkedTxn[] }>(`/api/dates/history/${historyId}/candidates`),
  });
  const linkedIds = new Set(linked.map((t) => t.txn_id));
  const choices = q.data?.candidates.filter((t) => !linkedIds.has(t.txn_id)) ?? [];
  const run = (fn: () => Promise<unknown>) => act(async () => {
    await fn();
    onDone();
  });

  const paidWith = linked.length > 0 && (
    <ul className="k-link k-link-list">
      {linked.map((t) => (
        <li key={t.txn_id}>
          <span>
            Paid with {t.merchant || "a payment"} · {inr(t.amount_paise)}
          </span>{" "}
          <button
            type="button"
            className="btn-why"
            disabled={busy}
            onClick={() =>
              void run(() =>
                post(`/api/dates/history/${historyId}/unlink`, {
                  txn_id: t.txn_id,
                }),
              )
            }
          >
            Unlink<span className="visually-hidden"> {t.merchant}</span>
          </button>
        </li>
      ))}
    </ul>
  );
  return (
    <div className="k-link">
      {paidWith}
      <h4 className="k-label">{linked.length ? "Add another payment" : "Which payment was this?"}</h4>
      {q.isPending && <CardsSkeleton label="Looking for payments" rows={[2]} />}
      {q.isError && (
        <p role="alert">
          Couldn't load your payments.{" "}
          <button type="button" className="k-btn" onClick={() => void q.refetch()}>Try again</button>
        </p>
      )}
      {q.isSuccess && choices.length === 0 && (
        <p>{linked.length ? "No other payments around that day." : "No payments of yours around that day."}</p>
      )}
      <ul className="k-link-list">
        {choices.map((t) => (
          <li key={t.txn_id}>
            <span>
              {t.merchant || "Payment"} · {inr(t.amount_paise)} · {shortDate(t.day)}
            </span>
            <button
              type="button"
              className="btn-why"
              disabled={busy}
              onClick={() =>
                void run(() =>
                  post(`/api/dates/history/${historyId}/link`, {
                    txn_id: t.txn_id,
                  }),
                )
              }
            >
              Link<span className="visually-hidden"> {t.merchant}</span>
            </button>
          </li>
        ))}
      </ul>
      {err && <p role="alert">{err}</p>}
    </div>
  );
}
