import { useEffect, useRef, useState } from "react";
import { useQueries } from "@tanstack/react-query";
import { Retry } from "@/components/ui/retry";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { useCommitments } from "@/money/fixed/api";
import { ordinal } from "@/money/fixed/words";
import { inr, shiftMonth, shortDate } from "@/money/format";
import { monthQuery, payeeOf } from "@/money/transactions/api";
import type { CommitmentOut, TxnRow } from "@/services/generated";
import { todayIst } from "@/utils/day";

const row = "flex w-full min-h-14 items-center justify-between gap-3 border-b border-separator py-2 text-left text-label-md hover:bg-raised";
const heading = "mb-1 mt-4 text-label-sm text-muted-foreground";

// The next scheduled day is for ordering only. The plan determines what is actually owed.
function next(c: CommitmentOut, today: string) {
  const current = today.slice(0, 7);
  const start = [current, c.start_month, c.first_month, c.paused_until && shiftMonth(c.paused_until, 1)].filter(Boolean).sort().at(-1)!;
  for (let i = 0; i <= 12; i++) {
    const ym = shiftMonth(start, i);
    if (c.end_month && ym > c.end_month) break;
    const [year, month] = ym.split("-").map(Number);
    if (c.frequency === "yearly" && c.due_month && c.due_month !== month) continue;
    if (c.every_months > 1 && c.first_month) {
      const [y, m] = c.first_month.split("-").map(Number);
      if (((year! - y!) * 12 + month! - m!) % c.every_months) continue;
    }
    const day = Math.min(new Date(Date.UTC(year!, month!, 0)).getUTCDate(), c.day_of_month);
    const when = ym + "-" + String(day).padStart(2, "0");
    if (when >= today) return when;
  }
  return "9999";
}

export function Payments({ onEdit }: { onEdit: (item: TxnRow | CommitmentOut) => void }) {
  const fixed = useCommitments();
  const today = todayIst();
  const [depth, setDepth] = useState(1);
  const months = useQueries({ queries: Array.from({ length: depth }, (_, i) => monthQuery(shiftMonth(today.slice(0, 7), -i))) });
  const rows = months.flatMap(q => q.data ?? []);
  const end = useRef<HTMLDivElement>(null);
  const failed = months.find(q => q.error);
  const loading = months.some(q => q.isPending);
  const done = depth >= 3 && months.slice(-3).every(q => q.data?.length === 0);
  const fillRecent = rows.length < 8;
  useEffect(() => {
    if (!end.current || failed || done || loading) return;
    const more = () => setDepth(depth + 1);
    // Fill Just paid even when the month has only just started.
    if (fillRecent) {
      const timer = setTimeout(more, 0);
      return () => clearTimeout(timer);
    }
    const observer = new IntersectionObserver(([entry]) => { if (entry?.isIntersecting) more(); });
    observer.observe(end.current);
    return () => observer.disconnect();
  }, [depth, failed, loading, done, fillRecent]);

  const bills = (fixed.data ?? []).map(c => ({ c, day: next(c, today) }))
    .sort((a, b) => Number(b.c.active) - Number(a.c.active) || a.day.localeCompare(b.day) || a.c.label.localeCompare(b.c.label));
  const payment = (t: TxnRow) => (
    <button type="button" className={row} key={t.txn_id} onClick={() => onEdit(t)}>
      <span className="min-w-0 truncate">{payeeOf(t)}
        <span className="block truncate text-body-sm text-muted-foreground">{shortDate(t.occurred_on.slice(0, 10))} · {t.source_name}</span>
      </span>
      <span className="font-mono">{t.direction === "credit" && "+"}{inr(t.amount_paise)}</span>
    </button>
  );
  return <div>
    <h4 className={heading}>Just paid</h4>
    {rows.slice(0, 8).map(payment)}
    {!rows.length && done && <p>No recent payments.</p>}
    <h4 className={heading}>Fixed payments</h4>
    {fixed.error && <Retry message="Couldn't load fixed payments." onRetry={() => void fixed.refetch()} />}
    {bills.map(({ c, day }) => <button type="button" className={row} key={c.commitment_id} onClick={() => onEdit(c)}>
      <span className="min-w-0 truncate">{c.label} · {!c.active ? "Off" : c.end_month && day === "9999" ? "Ended" : ordinal(c.day_of_month)}</span>
      <span className="font-mono">{inr(c.amount_paise)}</span>
    </button>)}
    {fixed.data?.length === 0 && <p>No fixed payments.</p>}
    {rows.length > 8 && <h4 className={heading}>Earlier payments</h4>}
    {rows.slice(8).map(payment)}
    {failed && <Retry message="Couldn't load payments." onRetry={() => void failed.refetch()} />}
    <div ref={end} className="min-h-px">{loading && <CardsSkeleton label="Loading payments" rows={[2]} />}</div>
  </div>;
}
