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
    <p className="text-body-sm text-muted-foreground">
      <span>{freshness(account, now, movesSince)}</span>
      {offlineAt !== null ? (
        <span> · {offlineFrom(offlineAt, now)}</span>
      ) : (
        updatedAt > 0 && <span> · {refreshed(updatedAt, now)}</span>
      )}
    </p>
  );
}
