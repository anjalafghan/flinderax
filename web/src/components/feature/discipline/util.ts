// Small helpers for the Rewards & Disciplines page.
import type { Discipline } from "@/services/discipline";

export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

export const weekday = (iso: string) => new Date(`${iso}T00:00:00`).toLocaleDateString("en-IN", { weekday: "narrow" });
export const weekdayLong = (iso: string) =>
  new Date(`${iso}T00:00:00`).toLocaleDateString("en-IN", { weekday: "long", day: "numeric", month: "short" });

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
