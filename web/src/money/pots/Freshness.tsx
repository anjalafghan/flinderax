import { useOffline } from "@/hooks/useOffline";
import { useAccounts } from "@/money/api";
import type { AccountEarmarks } from "@/services/generated";
import { useNow } from "./useNow";
import { freshness, offlineFrom, refreshed, updatingFrom } from "./words";

/**
 * Where the spending account's balance came from and when, then how long ago the page was fetched
 * (S5-R11). An estimate says how many texts it adds; a saved copy says when it is from
 * (and, on a slow line, that the live one is coming) and never "Refreshed".
 */
export function Freshness({ account, updatedAt }: { account: AccountEarmarks | undefined; updatedAt: number }) {
  const now = useNow();
  const accounts = useAccounts();
  const saved = useOffline();
  if (!account) return null;
  const movesSince = accounts.data?.find((a) => a.account_id === account.account_id)?.moves_since ?? 0;
  return (
    <p className="text-body-sm text-muted-foreground">
      <span>{freshness(account, now, movesSince)}</span>
      {saved ? (
        <span> · {saved.updating ? updatingFrom(saved.at, now) : offlineFrom(saved.at, now)}</span>
      ) : (
        updatedAt > 0 && <span> · {refreshed(updatedAt, now)}</span>
      )}
    </p>
  );
}
