// The four places and the Date Jar's own pages, and which of them a path is on. Nav.tsx draws them.
import { Heart, Sun, UserRound, Wallet, type LucideIcon } from "lucide-react";

export interface Place {
  to: string;
  label: string;
  icon: LucideIcon;
  /** Other paths this place covers (People are Us, though they live at /people). */
  also?: string[];
}

export interface SubTab {
  to: string;
  label: string;
  /** Light up only on this exact path (the Jar would otherwise match every Dates page). */
  exact?: boolean;
}

/** The four places, in this order. */
export const PLACES: Place[] = [
  { to: "/", label: "Today", icon: Sun },
  { to: "/money", label: "Money", icon: Wallet },
  { to: "/joy", label: "Us", icon: Heart, also: ["/people"] },
  { to: "/me", label: "Me", icon: UserRound },
];

/** The Date Jar's own pages, under Us. Named "Dates" for screen readers. */
export const JAR_TABS: SubTab[] = [
  { to: "/joy", label: "Jar", exact: true },
  { to: "/joy/slips", label: "Slips" },
  { to: "/joy/kept", label: "Kept" },
  { to: "/joy/museum", label: "Museum" },
  { to: "/joy/year", label: "Calendar" },
  { to: "/joy/regulars", label: "Regulars" },
  { to: "/joy/middle", label: "Middle" },
];

const under = (pathname: string, p: string) => pathname === p || pathname.startsWith(`${p}/`);

/** The place a path belongs to. "/" only matches exactly, so it doesn't light up everything. */
export function placeFor(pathname: string): Place | undefined {
  return PLACES.find((p) => (p.to === "/" ? pathname === "/" : under(pathname, p.to) || (p.also ?? []).some((a) => under(pathname, a))));
}

/** The jar sub-tab a path is on, if any. */
export function jarTabFor(pathname: string): SubTab | undefined {
  return JAR_TABS.find((t) => (t.exact ? pathname === t.to || pathname === `${t.to}/` : under(pathname, t.to)));
}

/** "Mon, 7 Dec" and "Monday, 7 December" for today. */
export function todayLabel(long: boolean): string {
  const d = new Date();
  const day = d.toLocaleDateString("en-GB", { weekday: long ? "long" : "short" });
  const date = d.toLocaleDateString("en-GB", { day: "numeric", month: long ? "long" : "short" });
  return `${day}, ${date}`;
}

/** Where you are, as the top bar says it: "Us · Slips", or "Today · Monday, 7 December". */
export function placeLabel(pathname: string): string {
  const place = placeFor(pathname);
  if (!place) return "joy";
  if (place.to === "/") return `Today · ${todayLabel(true)}`;
  if (place.to === "/joy") {
    const sub = jarTabFor(pathname);
    return sub ? `${place.label} · ${sub.label}` : place.label;
  }
  return place.label;
}
