import type { AccountEarmarks } from "@/services/generated";
import { useNow } from "./useNow";
import { freshness, refreshed } from "./words";

/** Where the spending account's balance came from and when, then how long ago the page was fetched (S5-R11). */
export function Freshness({ account, updatedAt }: { account: AccountEarmarks | undefined; updatedAt: number }) {
  const now = useNow();
  if (!account) return null;
  return (
    <p className="m-0 inline-flex max-w-full flex-wrap items-center gap-x-1.5 self-start break-words rounded-pill border border-separator bg-raised px-3 py-1.5 font-mono text-label-sm tabular-nums text-foreground">
      <span>{freshness(account, now)}</span>
      {updatedAt > 0 && <span className="text-muted-foreground">· {refreshed(updatedAt, now)}</span>}
    </p>
  );
}
