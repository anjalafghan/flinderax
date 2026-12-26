import { PLACES, placeFor, subTabFor, subTabsFor } from "@/layout/places";

/** How a move reads: sideways between places and tabs, forwards into a page, back out of one. */
export type Move = "left" | "right" | "in" | "out";

/** Which way the next page comes from, by where the two pages sit in the menus. */
export function moveBetween(from: string, to: string): Move {
  const a = PLACES.findIndex((p) => p === placeFor(from));
  const b = PLACES.findIndex((p) => p === placeFor(to));
  if (a !== b) return b > a ? "left" : "right";
  const tabs = subTabsFor(to);
  const x = tabs.findIndex((t) => t === subTabFor(from));
  const y = tabs.findIndex((t) => t === subTabFor(to));
  if (x !== y && x >= 0 && y >= 0) return y > x ? "left" : "right";
  return to.split("/").length < from.split("/").length ? "out" : "in";
}
