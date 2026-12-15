import { useLayoutEffect, useRef } from "react";
import { Link, useLocation } from "react-router-dom";
import { Heart, Plus, type LucideIcon } from "lucide-react";

import { cn } from "@/utils/cn";
import { ScrollFade } from "@/components/ui/scroll-fade";
import { ModeToggle } from "@/components/ui/mode-toggle";
import { JoyMark } from "@/layout/JoyMark";
import { useJarHead, type JarHead } from "@/layout/jarHead";
import { JAR_TABS, PLACES, jarTabFor, placeFor, placeLabel, todayLabel } from "@/layout/places";

/** Dates' own faces, for the jar's chrome: Chewy for its titles, Sniglet for its labels. */
const HAND = "font-chewy";
const SNIGLET = "font-sniglet";

/** A sidebar row: an icon, a label, and the inverted pill when it is the current place. */
function RailLink({
  to,
  on,
  icon: Icon,
  children,
  nested,
  count,
  iconClass,
  labelClass,
}: {
  to: string;
  on: boolean;
  icon?: LucideIcon;
  children: string;
  nested?: boolean;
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
        nested ? cn("px-3.5", on ? "py-2 text-label-md" : "py-1.5 text-body-sm") : "px-4 py-2.5 text-label-md",
        on ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:bg-raised hover:text-foreground",
      )}
    >
      <span className="flex items-center gap-3">
        {Icon && <Icon className={cn("h-[18px] w-[18px]", iconClass)} strokeWidth={1.9} aria-hidden />}
        <span className={labelClass}>{children}</span>
      </span>
      {count !== undefined && <span className="font-mono text-label-sm tabular-nums">{count}</span>}
    </Link>
  );
}

/** The foot of the sidebar: the two of you (from the jar while it is open) and the day. */
function CoupleFoot({ jar }: { jar: JarHead | null }) {
  return (
    <div className="flex items-center gap-3 border-t border-separator px-2 pt-6">
      <span
        aria-hidden
        className="flex h-10 w-10 shrink-0 items-center justify-center rounded-pill border border-separator bg-raised text-foreground"
      >
        <Heart className="h-[18px] w-[18px]" strokeWidth={1.9} />
      </span>
      <span className="flex min-w-0 flex-col">
        <span className={cn("truncate text-label-md", jar && SNIGLET)}>{jar ? jar.couple : "Both of you"}</span>
        <span className="truncate text-body-sm text-muted-foreground">{jar?.turn ?? todayLabel(false)}</span>
      </span>
    </div>
  );
}

/**
 * Wide screens: the 240px sidebar. The four places are pills; Us lists the jar's pages under it on
 * a hairline while it is open. It is fixed, and the app leaves room for it (App.tsx, lg:pl-60).
 */
function Sidebar() {
  const { pathname } = useLocation();
  const current = placeFor(pathname);
  const jar = useJarHead();
  const us = current?.to === "/joy";
  const onSub = us ? jarTabFor(pathname) : undefined;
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
          {PLACES.map((p) => {
            const open = current?.to === p.to;
            const jarPlace = p.to === "/joy";
            return (
              <div key={p.to} className="flex flex-col gap-1">
                <RailLink
                  to={p.to}
                  on={open && !(jarPlace && onSub)}
                  icon={p.icon}
                  iconClass={us && jarPlace ? "fill-current text-accent-red" : undefined}
                  labelClass={us && jarPlace ? `${SNIGLET} text-foreground` : undefined}
                >
                  {p.label}
                </RailLink>
                {open && jarPlace && (
                  <div aria-label="Dates" role="navigation" className="mb-1 ml-5 flex flex-col gap-0.5 border-l border-separator pl-4">
                    {JAR_TABS.map((t) => (
                      <RailLink
                        key={t.to}
                        to={t.to}
                        on={onSub === t}
                        nested
                        count={t.to === "/joy" && jar ? jar.slips : undefined}
                        labelClass={onSub === t ? SNIGLET : undefined}
                      >
                        {t.label}
                      </RailLink>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </nav>
      </div>
      <CoupleFoot jar={us ? jar : null} />
    </aside>
  );
}

/** Below lg, the jar's pages as a row of pills under the bar; the current one is the inverted pill. */
function JarPills() {
  const { pathname } = useLocation();
  const on = jarTabFor(pathname);
  const current = useRef<HTMLAnchorElement>(null);
  useLayoutEffect(() => {
    current.current?.scrollIntoView?.({ inline: "nearest", block: "nearest" });
  }, [pathname]);
  if (placeFor(pathname)?.to !== "/joy") return null;
  return (
    <nav aria-label="Dates" className="px-4 pt-3 md:px-8 lg:hidden">
      <ScrollFade watch={pathname} className="-mx-4 scroll-px-4 gap-2 px-4 py-1 md:mx-0 md:px-0">
        {JAR_TABS.map((t) => {
          const lit = on === t;
          return (
            <Link
              key={t.to}
              ref={lit ? current : undefined}
              to={t.to}
              viewTransition
              aria-current={lit ? "page" : undefined}
              className={cn(
                "inline-flex shrink-0 items-center whitespace-nowrap rounded-pill border px-3.5 py-1.5 text-label-sm no-underline transition-colors duration-180 ease-state",
                lit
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

/** The jar's own top bar (wide screens, on the Jar itself): "{couple}: the date jar" and its two actions. */
function JarBar({ jar }: { jar: JarHead }) {
  return (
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
  );
}

/**
 * The top of every signed-in page. From lg up: the sidebar and a bar saying where you are (the jar
 * has its own). Below lg: a slim sticky bar (mark, day, theme), with the jar's pages as pills under
 * it while Us is open. The bottom tab bar is `TabBar`.
 */
export function Nav() {
  const { pathname } = useLocation();
  const jar = useJarHead();
  const onJar = (pathname === "/joy" || pathname === "/joy/") && jar !== null;
  return (
    <>
      <Sidebar />
      {onJar ? (
        <JarBar jar={jar} />
      ) : (
        <header className="sticky top-0 z-30 hidden h-20 items-center border-b border-separator/60 bg-canvas px-8 lg:flex">
          <p className="m-0 truncate font-display text-page-title">{placeLabel(pathname)}</p>
        </header>
      )}
      <header className="sticky top-0 z-30 flex items-center justify-between gap-2 border-b border-separator bg-sidebar px-4 pb-3 pt-[max(0.75rem,env(safe-area-inset-top))] lg:hidden">
        <Link to="/" className="inline-flex min-h-11 min-w-0 items-center gap-2.5 no-underline" aria-label="joy, today">
          <span aria-hidden className="flex h-7 w-7 shrink-0 items-center justify-center rounded-pill border border-separator bg-raised text-foreground">
            <Heart className="h-[15px] w-[15px] fill-current" />
          </span>
          <span className="min-w-0 truncate">
            <span className="text-card-title tracking-tight text-foreground">joy</span>
            <span className="ml-1.5 text-body-sm text-muted-foreground">· {todayLabel(false)}</span>
          </span>
        </Link>
        <ModeToggle className="text-muted-foreground hover:text-foreground" />
      </header>
      <JarPills />
    </>
  );
}

/** Phones and tablets: the four places in a bar along the bottom. The open one is the inverted tile. */
export function TabBar() {
  const { pathname } = useLocation();
  const current = placeFor(pathname);
  return (
    <nav
      aria-label="Main"
      className="fixed inset-x-0 bottom-0 z-40 grid grid-cols-4 gap-0.5 border-t border-separator bg-sidebar px-2 pb-[max(0.5rem,env(safe-area-inset-bottom))] pt-2 lg:hidden"
    >
      {PLACES.map((p) => {
        const active = current?.to === p.to;
        return (
          <Link
            key={p.to}
            to={p.to}
            viewTransition
            aria-current={active ? "page" : undefined}
            className={cn(
              "flex flex-col items-center justify-center gap-0.5 rounded-input py-1 text-label-sm no-underline transition-colors duration-180 ease-state",
              active ? "bg-primary text-primary-foreground" : "text-muted-foreground",
            )}
          >
            <p.icon className="h-[18px] w-[18px]" strokeWidth={active ? 2.2 : 1.9} aria-hidden />
            <span>{p.label}</span>
          </Link>
        );
      })}
    </nav>
  );
}
