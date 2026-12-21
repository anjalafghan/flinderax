import { useState } from "react";

import { pillClass } from "@/components/ui/panel";
import type { MoveRow } from "@/services/generated";
import { useMovedLess } from "./api";
import { inr } from "./format";

/**
 * "I moved less" (S2-R50): the bank showed only part of a tap, and that part was all that was
 * moved. Asks once in the server's own figure (what the bank showed), then shrinks the tap to it.
 */
export function MovedLess({ tap, name }: { tap: MoveRow; name: string }) {
  const [asking, setAsking] = useState(false);
  const write = useMovedLess();
  if (!asking)
    return (
      <button type="button" className={pillClass} onClick={() => setAsking(true)}>
        I moved less
      </button>
    );
  return (
    <div className="flex flex-wrap items-center gap-2">
      <p className="m-0 text-body-sm text-foreground">
        Only {inr(tap.seen_paise)} reached {name}?
      </p>
      <button type="button" className={pillClass} disabled={write.isPending} onClick={() => write.submit({ move_id: tap.move_id }, () => setAsking(false))}>
        Yes, I moved {inr(tap.seen_paise)}
      </button>
      <button type="button" className={pillClass} onClick={() => setAsking(false)}>
        Cancel
      </button>
      {write.error && <p className="m-0 w-full text-body-sm text-accent-red">{write.error.message}</p>}
    </div>
  );
}
