import { useEffect, useState } from "react";

import { lastSeen, remember } from "./last-seen";

/**
 * `value`, but for the first frame what it was when last on screen: a CSS transition then carries the
 * bar from there. With nothing remembered it is just `value`.
 */
export function useFrom<T>(key: string | undefined, value: T): T {
  const [shown, setShown] = useState<T>(() => (key ? (lastSeen<T>(key) ?? value) : value));
  const id = JSON.stringify(value);
  useEffect(() => {
    if (key) remember(key, value);
    const f = requestAnimationFrame(() => setShown(value));
    return () => cancelAnimationFrame(f);
  }, [key, id]); // eslint-disable-line react-hooks/exhaustive-deps -- compared by content
  return shown;
}
