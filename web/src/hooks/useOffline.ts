import { useSyncExternalStore } from "react";

// public/sw.js answers a read from its saved copy when the network is down, marking it with
// `x-joy-offline: 1` and the time it saved it in `x-joy-saved-at` (ms). React Query's dataUpdatedAt is
// when that answer arrived, not when the data was saved, so the saved time is kept here: set by an
// offline answer, cleared by the next live one.
let savedAt: number | null = null;
const listeners = new Set<() => void>();

/** Looks at one API response (services/api.ts calls this for every answer). */
export function noteResponse(response: Response): void {
  const offline = response.headers.get("x-joy-offline") === "1";
  const at = Number(response.headers.get("x-joy-saved-at"));
  const next = offline && Number.isFinite(at) && at > 0 ? at : null;
  if (next === savedAt) return;
  savedAt = next;
  listeners.forEach((l) => l());
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

/** When the latest answer was saved (ms), if it was an offline copy; `null` while answers are live. */
export function useOffline(): number | null {
  return useSyncExternalStore(subscribe, () => savedAt);
}
