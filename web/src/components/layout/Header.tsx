import { useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import {
  Heart,
  Plus,
  Search,
  SlidersHorizontal,
  Sparkles,
  Sprout,
  Sun,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import { motion } from "motion/react";

import { cn } from "@/utils/cn";
import { ScrollFade } from "@/components/ui/scroll-fade";
import { JoyMark } from "@/components/layout/JoyMark";
import { ModeToggle } from "@/components/ui/mode-toggle";
import { getCouple, keys as joyKeys } from "@/joy/api";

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
    prefixes: ["/money", "/cards", "/accounts", "/spending", "/plan", "/working"],
  },
  {
    to: "/life",
    label: "Life",
    icon: Sprout,
    prefixes: ["/life", "/glance", "/wedding", "/year", "/what-if", "/work", "/health"],
  },
  { to: "/joy", label: "Us", icon: Heart, prefixes: ["/joy", "/people"] },
  {
    to: "/week",
    label: "Review",
    icon: Sparkles,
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

/** Places the jump box knows besides the sections and their pages, with words people search by. */
const EXTRA_PLACES: { to: string; label: string; words: string }[] = [
  { to: "/spending/sort", label: "Sort new payees", words: "payees categorise categories merchants" },
  { to: "/plan#afford", label: "Can we afford it?", words: "afford buy purchase" },
  { to: "/working", label: "See the working", words: "safe to spend maths" },
  { to: "/joy/slips/new", label: "Add a slip", words: "date idea new slip" },
  { to: "/account", label: "Settings", words: "settings account notifications backup tokens" },
];

const under = (pathname: string, p: string) => pathname === p || pathname.startsWith(`${p}/`);

/** The tab whose prefixes match the path. "/" only matches exactly, so it doesn't light up everything. */
function activeTab(pathname: string): Tab | undefined {
  return TABS.find((t) => t.prefixes.some((p) => (p === "/" ? pathname === "/" : under(pathname, p))));
}

function subtabOn(t: SubTab, pathname: string): boolean {
  return t.exact ? pathname === t.to || pathname === `${t.to}/` : t.prefixes.some((p) => under(pathname, p));
}

/** "Mon, 7 Dec" and "Monday, 7 December" for today. */
function todayLabel(long: boolean): string {
  return new Date().toLocaleDateString("en-GB", {
    weekday: long ? "long" : "short",
    day: "numeric",
    month: long ? "long" : "short",
  });
}

/** Where you are, as the top bar says it: "Money · Spending", or "Today · Monday, 7 December". */
function placeLabel(pathname: string): string {
  if (pathname === "/account") return "Settings";
  const tab = activeTab(pathname);
  if (!tab) return "joy";
  if (tab.to === "/") return `Today · ${todayLabel(true)}`;
  const sub = SUBTABS[tab.to]?.items.find((i) => subtabOn(i, pathname));
  return sub ? `${tab.label} · ${sub.label}` : tab.label;
}

/**
 * Below lg, the open section's pages as a row of pills under the bar. The current one is the
 * inverted pill; the row scrolls sideways on a phone and keeps the current one in view.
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
    <nav aria-label={group.label} className="px-4 pt-3 md:px-8 lg:hidden">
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
                "inline-flex h-9 shrink-0 items-center whitespace-nowrap rounded-full border px-4 text-[13px] font-semibold no-underline transition-colors",
                on
                  ? "border-primary bg-primary text-primary-foreground"
                  : "border-separator bg-card text-muted-foreground hover:text-foreground",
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

/** A sidebar row: an icon, a label, and the inverted pill when it is the current place. */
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
        "relative flex items-center gap-3 rounded-full no-underline transition-colors",
        nested ? "min-h-8 px-3.5 text-[12px]" : "min-h-10 px-4 text-[13px] font-semibold",
        on ? "text-primary-foreground" : "text-muted-foreground hover:bg-raised hover:text-foreground",
      )}
    >
      {on && (
        <motion.span
          layoutId={nested ? "rail-sub" : "rail-main"}
          transition={{ type: "spring", stiffness: 520, damping: 42 }}
          className="absolute inset-0 rounded-full bg-primary"
          aria-hidden
        />
      )}
      {Icon && <Icon className="relative h-[18px] w-[18px]" strokeWidth={1.9} aria-hidden />}
      <span className={cn("relative", on && nested && "font-semibold")}>{children}</span>
    </Link>
  );
}

/** The foot of the sidebar: who this is for, and the day. */
function CoupleFoot() {
  const { data: couple } = useQuery({ queryKey: joyKeys.couple, queryFn: getCouple, retry: 1 });
  const who = couple?.in_couple && couple.partner_name ? `You & ${couple.partner_name}` : "Both of you";
  return (
    <div className="flex items-center gap-3 border-t border-separator px-2 pt-5">
      <span
        aria-hidden
        className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-separator bg-raised text-foreground"
      >
        <Heart className="h-[18px] w-[18px]" strokeWidth={1.9} />
      </span>
      <span className="flex min-w-0 flex-col">
        <span className="truncate text-[13px] font-semibold leading-[18px]">{who}</span>
        <span className="text-[12px] leading-4 text-muted-foreground">{todayLabel(false)}</span>
      </span>
    </div>
  );
}

/**
 * Wide screens: the sidebar. The five sections are pills; the open one lists its pages under it
 * on a hairline, so there is no second row of tabs. It is fixed, and the app leaves room for it
 * (App.tsx, lg:pl-60).
 */
function Sidebar({ current, inSettings }: { current: Tab | undefined; inSettings: boolean }) {
  const { pathname } = useLocation();
  return (
    <aside className="fixed inset-y-0 left-0 z-40 hidden w-60 flex-col justify-between gap-6 border-r border-separator bg-sidebar p-5 lg:flex">
      <div className="flex min-h-0 flex-col gap-7">
        <div className="flex items-center justify-between gap-2 px-1">
          <Link to="/" className="inline-flex items-center gap-3 no-underline" aria-label="joy, today">
            <JoyMark className="h-9 w-9 rounded-xl" />
            <span className="wordmark text-[18px] leading-none text-foreground">joy</span>
          </Link>
          <ModeToggle className="h-9 w-9 text-muted-foreground hover:text-foreground [&_svg]:h-[18px] [&_svg]:w-[18px]" />
        </div>
        <nav aria-label="Main" className="-mx-1 flex flex-col gap-1 overflow-y-auto px-1">
          {TABS.map((t) => {
            const open = current?.to === t.to;
            const group = SUBTABS[t.to];
            const onSub = open && group ? group.items.find((i) => subtabOn(i, pathname)) : undefined;
            return (
              <div key={t.to} className="flex flex-col gap-1">
                <RailLink to={t.to} on={open && !onSub} icon={t.icon}>
                  {t.label}
                </RailLink>
                {open && group && (
                  <div
                    aria-label={group.label}
                    role="navigation"
                    className="mb-1 ml-6 flex flex-col gap-0.5 border-l border-separator pl-3"
                  >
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
      </div>
      <div className="flex flex-col gap-3">
        <RailLink to="/account" on={inSettings} icon={SlidersHorizontal}>
          Settings
        </RailLink>
        <CoupleFoot />
      </div>
    </aside>
  );
}

/** Every place the app has, for the jump box. */
function usePlaces() {
  return useMemo(() => {
    const out: { to: string; label: string; words: string }[] = [];
    for (const t of TABS) {
      const group = SUBTABS[t.to];
      if (!group) out.push({ to: t.to, label: t.label, words: "" });
      else for (const i of group.items) out.push({ to: i.to, label: `${t.label} · ${i.label}`, words: group.label });
    }
    return [...out, ...EXTRA_PLACES];
  }, []);
}

/** The top bar's search: type a few letters of a page (payees, goals, dates) and go there. */
function JumpBox() {
  const navigate = useNavigate();
  const places = usePlaces();
  const [q, setQ] = useState("");
  const [open, setOpen] = useState(false);
  const [sel, setSel] = useState(0);
  const listId = useId();
  const needle = q.trim().toLowerCase();
  const hits = needle
    ? places.filter((p) => `${p.label} ${p.words}`.toLowerCase().includes(needle)).slice(0, 7)
    : [];
  const go = (to: string) => {
    setQ("");
    setOpen(false);
    navigate(to);
  };
  return (
    <div className="relative w-full max-w-md">
      <Search
        className="pointer-events-none absolute left-3.5 top-1/2 h-[18px] w-[18px] -translate-y-1/2 text-muted-foreground"
        aria-hidden
      />
      <input
        type="search"
        role="combobox"
        aria-label="Go to a page"
        aria-expanded={open && hits.length > 0}
        aria-controls={listId}
        placeholder="Search payees, goals, or dates…"
        value={q}
        onChange={(e) => {
          setQ(e.target.value);
          setSel(0);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onBlur={() => setTimeout(() => setOpen(false), 120)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            setSel((s) => Math.min(s + 1, hits.length - 1));
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            setSel((s) => Math.max(s - 1, 0));
          } else if (e.key === "Enter" && hits[sel]) {
            e.preventDefault();
            go(hits[sel].to);
          } else if (e.key === "Escape") {
            setOpen(false);
          }
        }}
        className="h-10 w-full rounded-[10px] border border-separator bg-card pl-10 pr-4 text-[14px] text-foreground placeholder:text-muted-foreground focus:border-foreground/40 focus:outline-none"
      />
      {open && hits.length > 0 && (
        <ul
          id={listId}
          role="listbox"
          className="absolute inset-x-0 top-[calc(100%+6px)] z-50 m-0 list-none overflow-hidden rounded-[14px] border border-separator bg-popover p-1.5 shadow-[0_18px_40px_-20px_rgb(0_0_0/0.5)]"
        >
          {hits.map((h, i) => (
            <li
              key={h.to}
              role="option"
              aria-selected={i === sel}
              onMouseDown={(e) => {
                e.preventDefault();
                go(h.to);
              }}
              onMouseEnter={() => setSel(i)}
              className={cn(
                "cursor-pointer rounded-[10px] px-3 py-2 text-[13px]",
                i === sel ? "bg-raised text-foreground" : "text-muted-foreground",
              )}
            >
              {h.label}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** The one action every page offers: log what you spent. */
function LogSpending({ compact }: { compact?: boolean }) {
  return (
    <Link
      to="/spending"
      viewTransition
      className={cn(
        "inline-flex shrink-0 items-center gap-1.5 rounded-full border border-foreground bg-card font-semibold text-foreground no-underline transition-colors hover:bg-raised",
        compact ? "h-9 px-3 text-[12px]" : "h-10 gap-2 px-4 text-[13px]",
      )}
    >
      <Plus className={compact ? "h-[15px] w-[15px]" : "h-[18px] w-[18px]"} aria-hidden />
      Log spending
    </Link>
  );
}

/**
 * The top of every signed-in page. From lg up: the sidebar, and a bar with where you are, the jump
 * box and Log spending. Below lg: a slim sticky bar (mark, day, Log spending), with the open
 * section's pages as pills under it.
 */
export function Header() {
  const { pathname } = useLocation();
  const current = activeTab(pathname);
  const inSettings = pathname === "/account";

  return (
    <>
      <Sidebar current={current} inSettings={inSettings} />
      <header className="sticky top-0 z-30 hidden h-20 items-center justify-between gap-6 border-b border-separator bg-canvas/85 px-8 backdrop-blur-xl lg:flex">
        <p className="m-0 truncate font-display text-[22px] leading-7 tracking-[-0.02em]">{placeLabel(pathname)}</p>
        <div className="flex flex-1 justify-center">
          <JumpBox />
        </div>
        <LogSpending />
      </header>
      <header className="sticky top-0 z-30 flex items-center justify-between gap-2 border-b border-separator bg-sidebar/90 px-4 pb-3 pt-[max(0.75rem,env(safe-area-inset-top))] backdrop-blur-xl lg:hidden">
        <Link to="/" className="inline-flex min-w-0 items-center gap-2.5 no-underline" aria-label="joy, today">
          <JoyMark className="h-7 w-7 rounded-full" />
          <span className="min-w-0 truncate">
            <span className="wordmark text-[16px] text-foreground">joy</span>
            <span className="ml-1.5 text-[12px] text-muted-foreground">· {todayLabel(false)}</span>
          </span>
        </Link>
        <span className="flex shrink-0 items-center gap-1">
          <ModeToggle className="h-9 w-9 text-muted-foreground [&_svg]:h-[18px] [&_svg]:w-[18px]" />
          <Link
            to="/account"
            title="Settings"
            aria-label="Settings"
            aria-current={inSettings ? "page" : undefined}
            className={cn(
              "inline-flex h-9 w-9 items-center justify-center rounded-full text-muted-foreground no-underline hover:bg-raised",
              inSettings && "bg-primary text-primary-foreground",
            )}
          >
            <SlidersHorizontal className="h-[18px] w-[18px]" strokeWidth={1.9} aria-hidden />
          </Link>
          <LogSpending compact />
        </span>
      </header>
      <SubTabs />
    </>
  );
}

/**
 * Phones and tablets: the five sections in a bar along the bottom. The open one is the inverted
 * tile, and it slides from one section to the next.
 */
export function TabBar() {
  const { pathname } = useLocation();
  const current = activeTab(pathname);
  return (
    <nav
      aria-label="Main"
      className="fixed inset-x-0 bottom-0 z-40 grid grid-cols-5 gap-1 border-t border-separator bg-sidebar/95 px-2 pb-[max(0.5rem,env(safe-area-inset-bottom))] pt-2 backdrop-blur-xl lg:hidden"
    >
      {TABS.map((t) => {
        const active = current?.to === t.to;
        return (
          <Link
            key={t.to}
            to={t.to}
            viewTransition
            aria-current={active ? "page" : undefined}
            className={cn(
              "relative flex flex-col items-center justify-center gap-0.5 rounded-[10px] py-1.5 text-[12px] font-semibold no-underline",
              active ? "text-primary-foreground" : "text-muted-foreground",
            )}
          >
            {active && (
              <motion.span
                layoutId="tab-tile"
                transition={{ type: "spring", stiffness: 520, damping: 40 }}
                aria-hidden
                className="absolute inset-0 rounded-[10px] bg-primary"
              />
            )}
            <t.icon className="relative h-[18px] w-[18px]" strokeWidth={active ? 2.2 : 1.9} aria-hidden />
            <span className="relative">{t.label}</span>
          </Link>
        );
      })}
    </nav>
  );
}
