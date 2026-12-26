import { useSyncExternalStore } from "react";

// public/sw.js answers a read from its saved copy when the network is down or slow, marking it with
// `x-joy-offline: 1`, the time it was asked for in `x-joy-saved-at` (ms) and, while the live answer is
// still coming, `x-joy-slow: 1`. React Query's dataUpdatedAt is when that answer arrived, not when the
// data was saved, so the saved time is kept here, by address: one screen's live answer says nothing
// about another's, so it must not clear the mark on money that is still the saved copy.
export interface Saved {
  at: number;
  /** The live answer is still on its way (a slow line), rather than failed (no signal). */
  updating: boolean;
}

/** The read every money figure on Today comes from. */
const PLAN = "/api/dashboard/summary";

const saved = new Map<string, Saved>();
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((l) => l());

/** Looks at one API response (services/api.ts calls this for every answer). */
export function noteResponse(url: string, response: Response): void {
  const at = Number(response.headers.get("x-joy-saved-at"));
  if (response.headers.get("x-joy-offline") === "1" && Number.isFinite(at) && at > 0)
    saved.set(url, { at, updating: response.headers.get("x-joy-slow") === "1" });
  else if (!saved.delete(url)) return;
  changed();
}

/** The live answer never came: what is on screen is an offline copy, no longer "updating". */
export function noteLateFailure(url: string): void {
  const was = saved.get(url);
  if (!was?.updating) return;
  saved.set(url, { ...was, updating: false });
  changed();
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

/** The saved copy the plan on screen came from; `null` while it is live. */
export function useOffline(): Saved | null {
  return useSyncExternalStore(subscribe, () => saved.get(PLAN) ?? null);
}
