import { useLayoutEffect, useRef } from "react";
import { Link, useLocation } from "react-router-dom";

import { ScrollFade } from "@/components/ui/scroll-fade";
import { cn } from "@/utils/cn";
import { placeFor, subTabFor, subTabsFor } from "@/layout/places";

/**
 * Below lg, the current place's pages as a row of pills under the bar (Money, Us and Me; Today has
 * none). The current one is the inverted pill. The row scrolls sideways in one line; targets are 44px.
 */
export function SubTabs() {
  const { pathname } = useLocation();
  const tabs = subTabsFor(pathname);
  const on = subTabFor(pathname);
  const current = useRef<HTMLAnchorElement>(null);
  useLayoutEffect(() => {
    current.current?.scrollIntoView?.({ inline: "nearest", block: "nearest" });
  }, [pathname]);
  const place = placeFor(pathname);
  if (!place || tabs.length === 0) return null;
  const jar = place.to === "/joy";
  return (
    <nav aria-label={`${place.label} pages`} className="px-4 pt-3 md:px-8 lg:hidden">
      <ScrollFade watch={pathname} className="-mx-4 scroll-px-4 gap-2 px-4 py-1 md:mx-0 md:px-0">
        {tabs.map((t) => {
          const lit = on === t;
          return (
            <Link
              key={t.to}
              ref={lit ? current : undefined}
              to={t.to}
              viewTransition
              aria-current={lit ? "page" : undefined}
              className={cn(
                "inline-flex min-h-11 min-w-11 shrink-0 justify-center items-center whitespace-nowrap rounded-pill border px-3.5 py-1.5 text-label-sm no-underline transition-colors duration-180 ease-state",
                jar && "font-sniglet",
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
