import { useState } from "react";
import { request, post } from "../api";
import { formatINR } from "@/utils/money";
import { shortDate } from "@/money/format";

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
  const [open, setOpen] = useState(false);
  const [list, setList] = useState<LinkedTxn[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const load = async () => {
    setError("");
    try {
      setList(
        (
          await request<{ candidates: LinkedTxn[] }>(
            "GET",
            `/api/dates/history/${historyId}/candidates`,
          )
        ).candidates,
      );
    } catch {
      setError("Couldn't load your payments. Try again.");
    }
  };
  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    setError("");
    try {
      await fn();
      onDone();
    } catch (e) {
      setError(e instanceof Error ? e.message : "That didn't work.");
    } finally {
      setBusy(false);
    }
  };

  const linkedIds = new Set(linked.map((t) => t.txn_id));
  const paidWith = linked.length > 0 && (
    <ul className="k-link k-link-list">
      {linked.map((t) => (
        <li key={t.txn_id}>
          <span>
            Paid with {t.merchant || "a payment"} · {formatINR(t.amount_paise)}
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
    <>
      {paidWith}
      <details
        className="k-link"
        open={open}
        onToggle={(e) => {
          const now = (e.currentTarget as HTMLDetailsElement).open;
          setOpen(now);
          if (now && list === null) void load();
        }}
      >
        <summary
          onClick={() => {
            if (!open && list === null) void load();
          }}
        >
          {linked.length ? "Add another payment" : "Which payment was this?"}
        </summary>
      {list && list.length === 0 && (
        <p>No payments of yours around that day.</p>
      )}
      <ul className="k-link-list">
        {(list ?? []).filter((t) => !linkedIds.has(t.txn_id)).map((t) => (
          <li key={t.txn_id}>
            <span>
              {t.merchant || "Payment"} · {formatINR(t.amount_paise)} · {shortDate(t.day)}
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
      {error && <p role="alert">{error}</p>}
      </details>
    </>
  );
}
