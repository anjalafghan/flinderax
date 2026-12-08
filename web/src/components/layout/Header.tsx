import { useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import {
  Award,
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

import { cn } from "@/utils/cn";
import { ScrollFade } from "@/components/ui/scroll-fade";
import { JoyMark } from "@/components/layout/JoyMark";
import { ModeToggle } from "@/components/ui/mode-toggle";
import { getCouple, keys as joyKeys } from "@/joy/api";
import { useSummary } from "@/hooks/usePlanner";
import { isBlankSummary } from "@/utils/setup";
import { useCheckinStatus } from "@/services/checkin";
import { disciplineApi, disciplineKey } from "@/services/discipline";
import { useHeroPhoto } from "@/components/feature/today/useHeroPhoto";
import { useJarHead, type JarHead } from "@/components/layout/jarHead";

/** Dates' own faces, for the jar's chrome: Chewy for its titles, Sniglet for its labels. */
const HAND = "font-chewy";
const SNIGLET = "font-sniglet";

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
  { to: "/rewards", label: "Rewards", icon: Award, prefixes: ["/rewards", "/discipline"] },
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
  const d = new Date();
  const day = d.toLocaleDateString("en-GB", { weekday: long ? "long" : "short" });
  const date = d.toLocaleDateString("en-GB", { day: "numeric", month: long ? "long" : "short" });
  return `${day}, ${date}`;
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
                "inline-flex shrink-0 items-center whitespace-nowrap rounded-pill border px-3.5 py-1.5 text-label-sm no-underline transition-colors duration-180 ease-state",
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
  badge,
  count,
  iconClass,
  labelClass,
}: {
  to: string;
  on: boolean;
  icon?: LucideIcon;
  children: string;
  nested?: boolean;
  badge?: number;
  /** A plain figure on the right (the jar's slip count). */
  count?: number;
  iconClass?: string;
  labelClass?: string;
}) {
  return (
    <Link
      to={to}
      viewTransition
      aria-current={on ? "page" : undefined}
      className={cn(
        "flex items-center justify-between gap-3 rounded-pill no-underline transition-colors duration-180 ease-state",
        nested
          ? cn("px-3.5", on ? "py-2 text-label-md" : "py-1.5 text-body-sm")
          : "px-4 py-2.5 text-label-md",
        on ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:bg-raised hover:text-foreground",
      )}
    >
      <span className="flex items-center gap-3">
        {Icon && <Icon className={cn("h-[18px] w-[18px]", iconClass)} strokeWidth={1.9} aria-hidden />}
        <span className={labelClass}>{children}</span>
      </span>
      {count !== undefined && <span className="font-mono text-label-sm tabular-nums">{count}</span>}
      {!!badge && (
        <span className="flex h-5 min-w-5 items-center justify-center rounded-pill bg-shade-2 px-1 font-mono text-label-sm tabular-nums text-on-shade">
          {badge}
        </span>
      )}
    </Link>
  );
}

/** The foot of the sidebar: the two of you (your latest kept-date photo, if there is one) and the day. */
function CoupleFoot({ jar }: { jar: JarHead | null }) {
  const { data: couple } = useQuery({ queryKey: joyKeys.couple, queryFn: getCouple, retry: 1 });
  const { data: summary } = useSummary();
  const photo = useHeroPhoto(!!couple?.in_couple);
  const who = couple?.in_couple && couple.partner_name ? `You & ${couple.partner_name}` : "Both of you";
  const left = summary?.spending && !isBlankSummary(summary) ? ` · ${summary.days_left}d left` : "";
  return (
    <div className="flex items-center gap-3 border-t border-separator px-2 pt-6">
      {photo ? (
        <img src={photo.url} alt="" className="photo-mono h-10 w-10 shrink-0 rounded-pill border border-separator object-cover" />
      ) : (
        <span
          aria-hidden
          className="flex h-10 w-10 shrink-0 items-center justify-center rounded-pill border border-separator bg-raised text-foreground"
        >
          <Heart className="h-[18px] w-[18px]" strokeWidth={1.9} />
        </span>
      )}
      <span className="flex min-w-0 flex-col">
        <span className={cn("truncate text-label-md", jar && SNIGLET)}>{jar ? jar.couple : who}</span>
        <span className="truncate text-body-sm text-muted-foreground">
          {jar?.turn ?? (
            <>
              {todayLabel(false)}
              {left}
            </>
          )}
        </span>
      </span>
    </div>
  );
}

/**
 * Wide screens: the sidebar (240px). The sections are pills, Settings last; the open one lists its
 * pages under it on a hairline. It is fixed, and the app leaves room for it (App.tsx, lg:pl-60).
 */
function Sidebar({ current, inSettings }: { current: Tab | undefined; inSettings: boolean }) {
  const { pathname } = useLocation();
  const { data: checkin } = useCheckinStatus();
  const reviewBadge = checkin?.status === "overdue" ? 1 : 0;
  // Rewards waiting: unlocked ones to claim, and partner rewards you owe.
  const { data: discipline } = useQuery({ queryKey: disciplineKey, queryFn: disciplineApi.overview, staleTime: 5 * 60_000, retry: false });
  const rewardsBadge =
    (Array.isArray(discipline?.rewards) ? discipline.rewards.filter((r) => r.state === "earned").length : 0) +
    (Array.isArray(discipline?.owed_by_me) ? discipline.owed_by_me.length : 0);
  const jar = useJarHead();
  const us = current?.to === "/joy";
  return (
    <aside className="fixed inset-y-0 left-0 z-40 hidden w-60 flex-col justify-between gap-6 border-r border-separator bg-sidebar p-6 lg:flex">
      <div className="flex min-h-0 flex-col gap-8">
        <div className="flex items-center justify-between gap-2 px-2">
          <Link to="/" className="inline-flex items-center gap-3 no-underline" aria-label="joy, today">
            {us ? (
              <span aria-hidden className="flex h-8 w-8 items-center justify-center rounded-pill border border-separator bg-raised">
                <Heart className="h-[17px] w-[17px] fill-current text-accent-red" />
              </span>
            ) : (
              <JoyMark className="h-9 w-9 rounded-xl" />
            )}
            <span className={cn("tracking-tight text-foreground", us ? `${HAND} text-[22px] tracking-wide` : "text-card-title")}>joy</span>
          </Link>
          <ModeToggle className="-mr-2 h-9 w-9 text-muted-foreground hover:text-foreground" />
        </div>
        <nav aria-label="Main" className="-mx-1 flex flex-col gap-2 overflow-y-auto px-1">
          {TABS.map((t) => {
            const open = current?.to === t.to;
            const group = SUBTABS[t.to];
            const onSub = open && group ? group.items.find((i) => subtabOn(i, pathname)) : undefined;
            return (
              <div key={t.to} className="flex flex-col gap-1">
                <RailLink
                  to={t.to}
                  on={open && !onSub}
                  icon={t.icon}
                  badge={t.to === "/week" ? reviewBadge : t.to === "/rewards" ? rewardsBadge : 0}
                  iconClass={us && t.to === "/joy" ? "fill-current text-accent-red" : undefined}
                  labelClass={us && t.to === "/joy" ? `${SNIGLET} text-foreground` : undefined}
                >
                  {t.label}
                </RailLink>
                {open && group && (
                  <div
                    aria-label={group.label}
                    role="navigation"
                    className="mb-1 ml-5 flex flex-col gap-0.5 border-l border-separator pl-4"
                  >
                    {group.items.map((i) => (
                      <RailLink
                        key={i.to}
                        to={i.to}
                        on={onSub === i}
                        nested
                        count={i.to === "/joy" && jar ? jar.slips : undefined}
                        labelClass={us && onSub === i ? SNIGLET : undefined}
                      >
                        {i.label}
                      </RailLink>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
          <RailLink to="/account" on={inSettings} icon={SlidersHorizontal}>
            Settings
          </RailLink>
        </nav>
      </div>
      <CoupleFoot jar={us ? jar : null} />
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
        placeholder="Search payees, goals, or dates..."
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
        className="w-full rounded-input border border-separator bg-card py-2 pl-10 pr-4 text-body-md text-foreground placeholder:text-muted-foreground focus:border-shade-3 focus:outline-none focus-visible:ring-2 focus-visible:ring-shade-3"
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
        "inline-flex shrink-0 items-center gap-1.5 rounded-pill border border-foreground bg-card text-foreground no-underline transition-colors duration-180 ease-state hover:bg-raised",
        compact ? "px-3 py-1.5 text-label-sm" : "gap-2 px-4 py-2 text-label-md",
      )}
    >
      <Plus className={compact ? "h-[15px] w-[15px]" : "h-[18px] w-[18px]"} aria-hidden />
      Log Spending
    </Link>
  );
}

/**
 * The top of every signed-in page. From lg up: the sidebar, and a bar with where you are, the jump
 * box and Log Spending. Below lg: a slim sticky bar (mark, day, Settings, Log Spending), with the
 * open section's pages as pills under it.
 */
export function Header() {
  const { pathname } = useLocation();
  const current = activeTab(pathname);
  const inSettings = pathname === "/account";
  const jar = useJarHead();
  const onJar = (pathname === "/joy" || pathname === "/joy/") && jar !== null;

  return (
    <>
      <Sidebar current={current} inSettings={inSettings} />
      {onJar ? (
        <header className="sticky top-0 z-30 hidden h-16 items-center justify-between gap-4 border-b border-separator bg-canvas px-8 lg:flex">
          <div className="flex min-w-0 items-center gap-3">
            <p className={cn("m-0 truncate text-page-title tracking-wide text-foreground", HAND)}>{jar.couple}: the date jar</p>
            <span className={cn("shrink-0 rounded-pill border border-separator bg-card px-2.5 py-0.5 text-label-sm text-blush", SNIGLET)}>
              tonight
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-3">
            <Link
              to="/joy/middle"
              className={cn(
                "rounded-pill border border-separator bg-card px-4 py-2 text-label-sm text-foreground no-underline transition-colors duration-180 ease-state hover:border-foreground",
                SNIGLET,
              )}
            >
              Can't agree? Check in separately
            </Link>
            <Link
              to="/joy/slips/new"
              className={cn(
                "inline-flex items-center gap-2 rounded-pill border border-foreground bg-card px-4 py-2 text-label-sm text-foreground no-underline transition-colors duration-180 ease-state hover:bg-raised",
                SNIGLET,
              )}
            >
              <Plus className="h-4 w-4 text-accent-red" strokeWidth={2.4} aria-hidden />
              Add a slip
            </Link>
          </div>
        </header>
      ) : (
        <header className="sticky top-0 z-30 hidden h-20 items-center justify-between gap-6 border-b border-separator/60 bg-canvas px-8 lg:flex">
          <p className="m-0 truncate font-display text-page-title">{placeLabel(pathname)}</p>
          <div className="flex max-w-md flex-1 justify-center">
            <JumpBox />
          </div>
          <LogSpending />
        </header>
      )}
      <header className="sticky top-0 z-30 flex items-center justify-between gap-2 border-b border-separator bg-sidebar px-4 pb-3 pt-[max(0.75rem,env(safe-area-inset-top))] lg:hidden">
        <Link to="/" className="inline-flex min-w-0 items-center gap-2.5 no-underline" aria-label="joy, today">
          <span aria-hidden className="flex h-7 w-7 shrink-0 items-center justify-center rounded-pill border border-separator bg-raised text-foreground">
            <Heart className="h-[15px] w-[15px] fill-current" />
          </span>
          <span className="min-w-0 truncate">
            <span className="text-card-title tracking-tight text-foreground">joy</span>
            <span className="ml-1.5 text-body-sm text-muted-foreground">· {todayLabel(false)}</span>
          </span>
        </Link>
        <span className="flex shrink-0 items-center gap-1.5">
          <Link
            to="/account"
            title="Settings"
            aria-label="Settings"
            aria-current={inSettings ? "page" : undefined}
            className={cn(
              "inline-flex h-9 w-9 items-center justify-center rounded-pill text-muted-foreground no-underline hover:bg-raised",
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
 * Phones and tablets: the six sections in a bar along the bottom. The open one is the inverted tile.
 */
export function TabBar() {
  const { pathname } = useLocation();
  const current = activeTab(pathname);
  return (
    <nav
      aria-label="Main"
      className="fixed inset-x-0 bottom-0 z-40 grid grid-cols-6 gap-0.5 border-t border-separator bg-sidebar px-2 pb-[max(0.5rem,env(safe-area-inset-bottom))] pt-2 lg:hidden"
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
              "flex flex-col items-center justify-center gap-0.5 rounded-input py-1 text-label-sm no-underline transition-colors duration-180 ease-state",
              active ? "bg-primary text-primary-foreground" : "text-muted-foreground",
            )}
          >
            <t.icon className="h-[18px] w-[18px]" strokeWidth={active ? 2.2 : 1.9} aria-hidden />
            <span>{t.label}</span>
          </Link>
        );
      })}
    </nav>
  );
}
