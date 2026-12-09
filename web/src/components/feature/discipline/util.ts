// Small helpers for the Rewards & Disciplines page.
import type { Discipline } from "@/services/discipline";
import { weekdayDay } from "@/services/people";

export { plural } from "@/utils/spending";

/** "M" for a Monday. Read from the text, so the viewer's time zone can't move the day. */
export const weekday = (iso: string) => weekdayDay(iso)[0];
/** "Mon 7 Dec". */
export const weekdayLong = weekdayDay;

export type IconKey = "gym" | "read" | "sleep" | "food" | "shop" | "walk" | "other";

/** A picture for a discipline, guessed from its name. */
export function iconFor(d: Pick<Discipline, "name" | "kind" | "watch_category">): IconKey {
  const n = d.name.toLowerCase();
  if (/gym|lift|workout|exercise|yoga/.test(n)) return "gym";
  if (/read|book|study/.test(n)) return "read";
  if (/sleep|bed|wake/.test(n)) return "sleep";
  if (/deliver|food|cook|swiggy|zomato|eat|meal/.test(n)) return "food";
  if (/buy|shop|spend|impulse/.test(n) || d.watch_category === "shopping") return "shop";
  if (/walk|step|run|cycle/.test(n)) return "walk";
  return "other";
}
