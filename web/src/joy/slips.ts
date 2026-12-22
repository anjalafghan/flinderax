// Searching the slips list. Pure.
import type { ActivityView, Group } from "./api";

export const norm = (s: string) =>
  s.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");

export function haystack(a: ActivityView): string {
  return norm(
    [a.title, a.place, a.tags.join(" "), a.setting, a.notes].join(" "),
  );
}

/** Every word of the query has to appear somewhere in the slip. */
export function matches(a: ActivityView, query: string): boolean {
  const words = norm(query).trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return true;
  const h = haystack(a);
  return words.every((w) => h.includes(w));
}

export interface Filtered {
  group: Group;
  items: ActivityView[];
}

/** A slip's guess in rupees, from its own words ("₹1,500" is 1500; "Free" is 0): to sort and narrow by, never to add up. */
export const guess = (a: ActivityView): number => Number(a.cost.replace(/[^\d]/g, "")) || 0;

export interface Narrow {
  /** Rupees at most; null is any. */
  upTo: number | null;
  /** A slip's own length ("Evening"); "" is any. */
  length: string;
  /** Kilometres from home at most; null is any. */
  within: number | null;
  /** One of the slip's own vibes; "" is any. */
  mood: string;
  cheapest: boolean;
}
export const ANY: Narrow = { upTo: null, length: "", within: null, mood: "", cheapest: false };

/** Whether anything but the order narrows the list. */
export const narrows = (by: Narrow) => by.upTo !== null || by.length !== "" || by.within !== null || by.mood !== "";

/** Home and apart plans go nowhere; a place whose distance isn't known is never "near". */
const near = (a: ActivityView, within: number) => a.setting_key === "home" || a.setting_key === "apart" || (a.km !== null && a.km <= within);

/** Every vibe in the jar, the most used first. */
export function moods(groups: Group[]): string[] {
  const n = new Map<string, number>();
  for (const t of groups.flatMap((g) => g.items.flatMap((a) => a.tags))) n.set(t, (n.get(t) ?? 0) + 1);
  return [...n].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([t]) => t);
}

export function filterGroups(
  groups: Group[],
  query: string,
  by: Narrow = ANY,
): { shown: Filtered[]; total: number } {
  const narrowed = narrows(by);
  const shown = groups
    .map((group) => ({
      group,
      items: group.items
        .filter((a) => matches(a, query) && (by.upTo === null || guess(a) <= by.upTo) && (by.length === "" || a.duration === by.length) && (by.within === null || near(a, by.within)) && (by.mood === "" || a.tags.includes(by.mood)))
        .sort((a, b) => (by.cheapest ? guess(a) - guess(b) : 0)),
    }))
    .filter((g) => g.items.length > 0 || (query.trim() === "" && !narrowed));
  return { shown, total: shown.reduce((n, g) => n + g.items.length, 0) };
}

export const slipsWord = (n: number) => (n === 1 ? "slip" : "slips");
