import { useEffect, useRef } from "react";

/**
 * Brings the element named by the URL hash into view once: the first time it exists. `deps` say
 * when to look again (data that draws the target arrived); a later refetch never scrolls the page back.
 */
export function useScrollToHashOnce(hash: string, deps: readonly unknown[]) {
  const done = useRef<string | null>(null);
  useEffect(() => {
    if (!hash || done.current === hash) return;
    const el = document.getElementById(hash.slice(1));
    if (!el) return;
    done.current = hash;
    el.scrollIntoView?.({ block: "start" });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hash, ...deps]);
}
