import { useOffline } from "@/hooks/useOffline";
import { useAccounts } from "@/money/api";
import type { AccountEarmarks } from "@/services/generated";
import { useNow } from "./useNow";
import { freshness, offlineFrom, refreshed } from "./words";

/**
 * Where the spending account's balance came from and when, then how long ago the page was fetched
 * (S5-R11). An estimate says how many texts it adds; an offline copy says when it was saved and
 * never "Refreshed".
 */
export function Freshness({ account, updatedAt }: { account: AccountEarmarks | undefined; updatedAt: number }) {
  const now = useNow();
  const accounts = useAccounts();
  const offlineAt = useOffline();
  if (!account) return null;
  const movesSince = accounts.data?.find((a) => a.account_id === account.account_id)?.moves_since ?? 0;
  return (
    <p className="m-0 inline-flex max-w-full flex-wrap items-center gap-x-1.5 self-start break-words rounded-pill border border-separator bg-raised px-3 py-1.5 font-mono text-label-sm tabular-nums text-foreground">
      <span>{freshness(account, now, movesSince)}</span>
      {offlineAt !== null ? (
        <span className="text-muted-foreground">· {offlineFrom(offlineAt, now)}</span>
      ) : (
        updatedAt > 0 && <span className="text-muted-foreground">· {refreshed(updatedAt, now)}</span>
      )}
    </p>
  );
}
