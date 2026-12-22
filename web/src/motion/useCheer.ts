import { useEffect, useRef } from "react";

import { success } from "@/utils/motion";
import { burst, PAPERS } from "./fx";
import { lastSeen, remember } from "./last-seen";

/** Throws paper from the element the moment `done` turns true after it was seen not done; never for one that was already. */
export function useCheer<T extends HTMLElement>(key: string, done: boolean) {
  const ref = useRef<T>(null);
  useEffect(() => {
    const was = lastSeen<boolean>(key);
    remember(key, done);
    if (!done || was !== false || !ref.current) return;
    const r = ref.current.getBoundingClientRect();
    burst({ x: r.right - 12, y: r.top, n: 60, colors: PAPERS, kinds: ["paper", "paper", "spark"], spread: 60, angle: -110 });
    success();
  }, [key, done]);
  return ref;
}
