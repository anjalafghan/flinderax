import { useLayoutEffect, useRef } from "react";
import { Link, useLocation } from "react-router-dom";
import {
  ClipboardCheck,
  Heart,
  Route,
  Settings,
  Sun,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import { motion } from "motion/react";

import { cn } from "@/utils/cn";
import { ScrollFade } from "@/components/ui/scroll-fade";
import { ProgressiveBlur } from "@/components/magicui/progressive-blur";
import { JoyMark } from "@/components/layout/JoyMark";

interface Tab {
  to: string;
  label: string;
  icon: LucideIcon;
  /** Paths that light this tab up, so the Money tab stays lit on the Cards, Accounts and Spending pages. */
  prefixes: string[];
}

interface SubTab {
  to: string;
  label: string;
  prefixes: string[];
  /** Light up only on this exact path (the Jar would otherwise match every Dates page). */
  exact?: boolean;
}

const TABS: Tab[] = [
  { to: "/", label: "Today", icon: Sun, prefixes: ["/"] },
  {
    to: "/money",
    label: "Money",
    icon: Wallet,
    prefixes: [
      "/money",
      "/cards",
      "/accounts",
      "/spending",
      "/plan",
      "/working",
    ],
  },
  {
    to: "/life",
    label: "Life",
    icon: Route,
    prefixes: [
      "/life",
      "/glance",
      "/wedding",
      "/year",
      "/what-if",
      "/work",
      "/health",
    ],
  },
  { to: "/joy", label: "Us", icon: Heart, prefixes: ["/joy", "/people"] },
  {
    to: "/week",
    label: "Review",
    icon: ClipboardCheck,
    prefixes: ["/week", "/review", "/checkin"],
  },
];

/** The pages inside a tab, keyed by the tab's path. Every tab but Today has them, in the same style. */
const SUBTABS: Record<string, { label: string; items: SubTab[] }> = {
  "/money": {
    label: "Money",
    items: [
      { to: "/money", label: "Overview", prefixes: ["/money"] },
      { to: "/spending", label: "Spending", prefixes: ["/spending"] },
      { to: "/cards", label: "Cards", prefixes: ["/cards"] },
      { to: "/accounts", label: "Accounts", prefixes: ["/accounts"] },
      { to: "/plan", label: "Budget", prefixes: ["/plan", "/working"] },
    ],
  },
  "/life": {
    label: "Life",
    items: [
      { to: "/glance", label: "At a glance", prefixes: ["/glance"] },
      { to: "/life", label: "Life line", prefixes: ["/life", "/wedding"] },
      { to: "/year", label: "Year ahead", prefixes: ["/year"] },
      { to: "/what-if", label: "What if", prefixes: ["/what-if"] },
      { to: "/work", label: "Work", prefixes: ["/work"] },
      { to: "/health", label: "Health", prefixes: ["/health"] },
    ],
  },
  // Named "Dates" for screen readers: it is the date jar's own menu, plus the wider circle.
  "/joy": {
    label: "Dates",
    items: [
      { to: "/joy", label: "Jar", prefixes: ["/joy"], exact: true },
      { to: "/joy/slips", label: "Slips", prefixes: ["/joy/slips"] },
      { to: "/joy/kept", label: "Kept", prefixes: ["/joy/kept"] },
      { to: "/joy/museum", label: "Museum", prefixes: ["/joy/museum"] },
      { to: "/joy/year", label: "Calendar", prefixes: ["/joy/year"] },
      { to: "/joy/regulars", label: "Regulars", prefixes: ["/joy/regulars"] },
      { to: "/joy/middle", label: "Middle", prefixes: ["/joy/middle"] },
      { to: "/people", label: "Circle", prefixes: ["/people"] },
    ],
  },
  "/week": {
    label: "Review",
    items: [
      { to: "/week", label: "This week", prefixes: ["/week"] },
      { to: "/review", label: "Month", prefixes: ["/review"] },
      { to: "/checkin", label: "Quarter", prefixes: ["/checkin"] },
    ],
  },
};

const under = (pathname: string, p: string) =>
  pathname === p || pathname.startsWith(`${p}/`);

/** The tab whose prefixes match the path. "/" only matches exactly, so it doesn't light up everything. */
function activeTab(pathname: string): Tab | undefined {
  return TABS.find((t) =>
    t.prefixes.some((p) => (p === "/" ? pathname === "/" : under(pathname, p))),
  );
}

function subtabOn(t: SubTab, pathname: string): boolean {
  return t.exact
    ? pathname === t.to || pathname === `${t.to}/`
    : t.prefixes.some((p) => under(pathname, p));
}

/**
 * Below lg, the open section's pages as a row of pills under the bar, the way Music and Photos
 * switch views. It scrolls sideways on a phone and keeps the current one in view.
 */
export function SubTabs() {
  const { pathname } = useLocation();
  const tab = activeTab(pathname);
  const group = tab && SUBTABS[tab.to];
  const current = useRef<HTMLAnchorElement>(null);
  useLayoutEffect(() => {
    current.current?.scrollIntoView?.({ inline: "nearest", block: "nearest" });
  }, [pathname]);
  if (!group) return null;
  return (
    <nav aria-label={group.label} className="mt-1 lg:hidden">
      <ScrollFade watch={pathname} className="-mx-4 scroll-px-4 gap-2 px-4 py-1 md:mx-0 md:px-0">
        {group.items.map((t) => {
          const on = subtabOn(t, pathname);
          return (
            <Link
              key={t.to}
              ref={on ? current : undefined}
              to={t.to}
              viewTransition
              aria-current={on ? "page" : undefined}
              className={cn(
                "inline-flex h-9 shrink-0 items-center whitespace-nowrap rounded-full px-4 text-[15px] no-underline transition-colors",
                on ? "bg-foreground font-semibold text-background" : "bg-fill text-foreground hover:bg-fill/70",
              )}
            >
              {t.label}
            </Link>
          );
        })}
      </ScrollFade>
    </nav>
  );
}

/** A sidebar row: an icon, a label, a filled pill when it is the current place. */
function RailLink({
  to,
  on,
  icon: Icon,
  children,
  nested,
}: {
  to: string;
  on: boolean;
  icon?: LucideIcon;
  children: string;
  nested?: boolean;
}) {
  return (
    <Link
      to={to}
      viewTransition
      aria-current={on ? "page" : undefined}
      className={cn(
        "relative flex min-h-9 items-center gap-2.5 rounded-[8px] px-2.5 text-[15px] no-underline",
        nested && "pl-[38px] text-[14px]",
        on ? "font-semibold text-foreground" : "text-foreground/85 hover:bg-fill/60",
      )}
    >
      {on && (
        <motion.span
          layoutId={nested ? "rail-sub" : "rail-main"}
          transition={{ type: "spring", stiffness: 500, damping: 42 }}
          className={cn("absolute inset-0 rounded-[8px]", nested ? "bg-fill" : "bg-fill")}
          aria-hidden
        />
      )}
      {Icon && <Icon className="relative h-[18px] w-[18px] text-tint" strokeWidth={1.9} aria-hidden />}
      <span className="relative">{children}</span>
    </Link>
  );
}

/**
 * Wide screens: a macOS sidebar. Each section lists its pages under it while it is open, so there is
 * no second row of tabs. It is fixed, and the app leaves room for it (App.tsx, lg:pl-64).
 */
function Sidebar({ current, inSettings }: { current: Tab | undefined; inSettings: boolean }) {
  const { pathname } = useLocation();
  return (
    <aside className="material fixed inset-y-0 left-0 z-40 hidden w-64 flex-col gap-6 px-3 py-6 [box-shadow:inset_-0.5px_0_0_hsl(var(--separator))] lg:flex">
      <Link to="/" className="inline-flex items-center gap-2.5 px-2.5 no-underline" aria-label="joy, today">
        <JoyMark className="h-8 w-8 rounded-[9px]" />
        <span className="wordmark text-[22px] leading-none">joy</span>
      </Link>
      <nav aria-label="Main" className="flex flex-col gap-0.5 overflow-y-auto">
        {TABS.map((t) => {
          const open = current?.to === t.to;
          const group = SUBTABS[t.to];
          const onSub = open && group ? group.items.find((i) => subtabOn(i, pathname)) : undefined;
          return (
            <div key={t.to} className="flex flex-col gap-0.5">
              <RailLink to={t.to} on={open && !onSub} icon={t.icon}>
                {t.label}
              </RailLink>
              {open && group && (
                <div aria-label={group.label} role="navigation" className="mb-1.5 flex flex-col gap-0.5">
                  {group.items.map((i) => (
                    <RailLink key={i.to} to={i.to} on={onSub === i} nested>
                      {i.label}
                    </RailLink>
                  ))}
                </div>
              )}
            </div>
          );
        })}
      </nav>
      <div className="mt-auto">
        <RailLink to="/account" on={inSettings} icon={Settings}>
          Settings
        </RailLink>
      </div>
    </aside>
  );
}

/**
 * The top of every signed-in page. From lg up the sidebar carries everything; below it a slim bar
 * has the mark and Settings, and the open section's pages sit under it as pills.
 */
export function Header() {
  const { pathname } = useLocation();
  const current = activeTab(pathname);
  const inSettings = pathname === "/account";

  return (
    <header className="relative z-30 mx-auto w-full max-w-[1040px] px-4 pt-[max(0.75rem,env(safe-area-inset-top))] md:px-8 lg:pt-6">
      <Sidebar current={current} inSettings={inSettings} />
      <div className="flex h-11 items-center justify-between lg:hidden">
        <Link to="/" className="inline-flex min-h-11 items-center gap-2 no-underline" aria-label="joy, today">
          <JoyMark className="h-7 w-7 rounded-[8px]" />
          <span className="wordmark text-[20px] leading-none">joy</span>
        </Link>
        <Link
          to="/account"
          title="Settings"
          aria-label="Settings"
          aria-current={inSettings ? "page" : undefined}
          className={cn(
            "inline-flex h-11 w-11 items-center justify-center rounded-full text-tint no-underline hover:bg-fill",
            inSettings && "bg-fill",
          )}
        >
          <Settings className="h-[22px] w-[22px]" strokeWidth={1.8} aria-hidden />
        </Link>
      </div>
      <SubTabs />
    </header>
  );
}

/** Phones and tablets: a floating tab bar at the bottom, over a progressive blur of the page. */
export function TabBar() {
  const { pathname } = useLocation();
  const current = activeTab(pathname);
  return (
    <>
      <ProgressiveBlur
        position="bottom"
        height="7rem"
        className="pointer-events-none fixed inset-x-0 bottom-0 z-30 lg:hidden"
      />
      <nav
        aria-label="Main"
        className="fixed inset-x-3 bottom-[max(0.75rem,env(safe-area-inset-bottom))] z-40 lg:hidden"
      >
        <ul className="material mx-auto grid max-w-md grid-cols-5 rounded-full p-1 shadow-[0_8px_30px_-10px_rgb(0_0_0/0.3)]">
          {TABS.map((t) => {
            const active = current?.to === t.to;
            return (
              <li key={t.to}>
                <Link
                  to={t.to}
                  viewTransition
                  aria-current={active ? "page" : undefined}
                  className={cn(
                    "relative flex min-h-[54px] flex-col items-center justify-center gap-0.5 rounded-full text-[11px] font-medium no-underline",
                    active ? "text-tint" : "text-foreground/70 hover:text-foreground",
                  )}
                >
                  {active && (
                    <motion.span
                      layoutId="tabbar-thumb"
                      transition={{ type: "spring", stiffness: 500, damping: 40 }}
                      className="absolute inset-0 rounded-full bg-fill"
                      aria-hidden
                    />
                  )}
                  <t.icon className="relative h-[22px] w-[22px]" strokeWidth={active ? 2.2 : 1.8} aria-hidden />
                  <span className="relative">{t.label}</span>
                </Link>
              </li>
            );
          })}
        </ul>
      </nav>
    </>
  );
}
