import { useSyncExternalStore } from "react";

/**
 * What the date jar tells the chrome around it while it is open: the couple's names for the title,
 * how many slips are in the jar for the sidebar, and whose turn it is for the sidebar's foot.
 * The jar sets it when it loads and clears it when it closes; every other page sees null.
 */
export interface JarHead {
  couple: string;
  slips: number;
  turn: string | null;
}

let current: JarHead | null = null;
const listeners = new Set<() => void>();

export function setJarHead(next: JarHead | null) {
  if (
    current === next ||
    (current && next && current.couple === next.couple && current.slips === next.slips && current.turn === next.turn)
  )
    return;
  current = next;
  for (const l of listeners) l();
}

function subscribe(l: () => void) {
  listeners.add(l);
  return () => listeners.delete(l);
}

export function useJarHead(): JarHead | null {
  return useSyncExternalStore(subscribe, () => current, () => null);
}
