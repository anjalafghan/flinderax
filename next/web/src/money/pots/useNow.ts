import { useEffect, useState } from "react";

/**
 * The time, renewed every minute, so "5 min ago" keeps counting without a refetch. The timer only runs
 * while the page is visible; coming back to it renews the time at once, so a label never reads stale.
 */
export function useNow(everyMs = 60_000): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let id: ReturnType<typeof setInterval> | undefined;
    const stop = () => {
      if (id !== undefined) clearInterval(id);
      id = undefined;
    };
    const start = () => {
      if (id === undefined) id = setInterval(() => setNow(new Date()), everyMs);
    };
    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        setNow(new Date());
        start();
      } else stop();
    };
    if (document.visibilityState === "visible") start();
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      stop();
    };
  }, [everyMs]);
  return now;
}
