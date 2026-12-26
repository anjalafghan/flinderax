// The four places and the Date Jar's own pages, and which of them a path is on. Nav.tsx draws them.
import { Heart, Sun, UserRound, Wallet, type LucideIcon } from "lucide-react";

export interface Place {
  to: string;
  label: string;
  icon: LucideIcon;
  /** Other paths this place covers (People are Us, though they live at /people). */
  also?: string[];
  /** The colour its tab icon takes while it is the open place (the phone tab bar). */
  tint: string;
}

export interface SubTab {
  to: string;
  label: string;
  /** Light up only on this exact path (the Jar would otherwise match every Dates page). */
  exact?: boolean;
  /** Other paths that light this tab (Budget is also Fixed payments, Goals and Pay and settings). */
  also?: string[];
}

/** The four places, in this order. */
export const PLACES: Place[] = [
  { to: "/", label: "Today", icon: Sun, tint: "text-accent-amber" },
  { to: "/money", label: "Money", icon: Wallet, tint: "text-accent-emerald" },
  { to: "/joy", label: "Us", icon: Heart, also: ["/people"], tint: "text-accent-red" },
  { to: "/me", label: "Me", icon: UserRound, tint: "text-accent-blue" },
];

/** The Date Jar's own pages, under Us. Named "Dates" for screen readers. */
export const JAR_TABS: SubTab[] = [
  { to: "/joy", label: "Jar", exact: true },
  { to: "/joy/slips", label: "Slips" },
  { to: "/joy/kept", label: "Kept" },
  { to: "/joy/museum", label: "Museum" },
  { to: "/joy/calendar", label: "Calendar" },
  { to: "/joy/year", label: "Year" },
  { to: "/joy/regulars", label: "Regulars" },
  { to: "/joy/middle", label: "Middle" },
];

/** Money's pages. Spending keeps the old /money/transactions path. */
export const MONEY_TABS: SubTab[] = [
  { to: "/money", label: "Overview", exact: true },
  { to: "/money/transactions", label: "Spending" },
  { to: "/money/cards", label: "Cards" },
  { to: "/money/accounts", label: "Accounts" },
  { to: "/money/budget", label: "Budget", also: ["/money/planning", "/money/fixed", "/money/goals", "/money/plan"] },
];

/** Us: the jar's pages, then People (which live at /people). */
export const US_TABS: SubTab[] = [...JAR_TABS, { to: "/people", label: "People" }];

/** Me. Month review is routed before its page exists (MePlanned); This week and Treats have their own routes. */
export const ME_TABS: SubTab[] = [
  { to: "/me", label: "Habits", exact: true },
  { to: "/me/week", label: "This week" },
  { to: "/me/review", label: "Month review" },
  { to: "/me/treats", label: "Treats" },
  { to: "/me/health", label: "Health" },
  { to: "/me/settings", label: "Settings" },
];

const under = (pathname: string, p: string) => pathname === p || pathname.startsWith(`${p}/`);

/** The place a path belongs to. "/" only matches exactly, so it doesn't light up everything. */
export function placeFor(pathname: string): Place | undefined {
  return PLACES.find((p) => (p.to === "/" ? pathname === "/" : under(pathname, p.to) || (p.also ?? []).some((a) => under(pathname, a))));
}

/** The tabs under the place a path is on (none for Today or an unknown path). */
export function subTabsFor(pathname: string): SubTab[] {
  switch (placeFor(pathname)?.to) {
    case "/money":
      return MONEY_TABS;
    case "/joy":
      return US_TABS;
    case "/me":
      return ME_TABS;
    default:
      return [];
  }
}

const lit = (t: SubTab, pathname: string) =>
  t.exact ? pathname === t.to || pathname === `${t.to}/` : [t.to, ...(t.also ?? [])].some((p) => under(pathname, p));

/** The tab a path is on, if any. */
export function subTabFor(pathname: string): SubTab | undefined {
  return subTabsFor(pathname).find((t) => lit(t, pathname));
}

/** The jar sub-tab a path is on, if any. */
export function jarTabFor(pathname: string): SubTab | undefined {
  return JAR_TABS.find((t) => lit(t, pathname));
}

/** "Mon, 7 Dec" and "Monday, 7 December" for today. */
export function todayLabel(long: boolean): string {
  const d = new Date();
  const day = d.toLocaleDateString("en-GB", { weekday: long ? "long" : "short" });
  const date = d.toLocaleDateString("en-GB", { day: "numeric", month: long ? "long" : "short" });
  return `${day}, ${date}`;
}

/** Where you are, as the top bar says it: "Us · Slips", "Money · Budget", or "Today · Monday, 7 December". */
export function placeLabel(pathname: string): string {
  const place = placeFor(pathname);
  if (!place) return "joy";
  if (place.to === "/") return `Today · ${todayLabel(true)}`;
  const sub = subTabFor(pathname);
  return sub ? `${place.label} · ${sub.label}` : place.label;
}
