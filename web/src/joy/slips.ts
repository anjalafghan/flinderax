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
  cheapest: boolean;
}
export const ANY: Narrow = { upTo: null, length: "", cheapest: false };

export function filterGroups(
  groups: Group[],
  query: string,
  by: Narrow = ANY,
): { shown: Filtered[]; total: number } {
  const narrowed = by.upTo !== null || by.length !== "";
  const shown = groups
    .map((group) => ({
      group,
      items: group.items
        .filter((a) => matches(a, query) && (by.upTo === null || guess(a) <= by.upTo) && (by.length === "" || a.duration === by.length))
        .sort((a, b) => (by.cheapest ? guess(a) - guess(b) : 0)),
    }))
    .filter((g) => g.items.length > 0 || (query.trim() === "" && !narrowed));
  return { shown, total: shown.reduce((n, g) => n + g.items.length, 0) };
}

export const slipsWord = (n: number) => (n === 1 ? "slip" : "slips");
