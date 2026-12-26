import type { KeptView } from "./types";

/** Days a date stays a full card while nobody has rated it. */
const FRESH_DAYS = 14;

/** A date that is over and done with: rated, or too long ago to still be waiting for it. */
export function isDone(h: KeptView, today: string): boolean {
  if (h.sealed || !h.day || h.day >= today) return false;
  return h.rating !== null || (Date.parse(today) - Date.parse(h.day)) / 86_400_000 > FRESH_DAYS;
}
