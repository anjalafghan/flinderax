// The segmented bar of a page's sections (docs/design.md: the current place is inverted).
import { cn } from "@/utils/cn";

/** The segmented bar of a page's sections ("This month · Bills · Goals"): a card strip, the open one inverted. */
export const segBarClass =
  "flex min-w-0 max-w-full self-start overflow-hidden rounded-input border border-separator bg-card p-1";

/** The scrolling row inside the bar (a ScrollFade): no scrollbar, the open item kept in view. */
export const segRowClass = "min-w-0 items-center py-0";

/** One item of the segmented bar. */
export function segItemClass(on: boolean): string {
  return cn(
    "inline-flex min-h-11 shrink-0 md:min-h-9 items-center gap-1 whitespace-nowrap rounded-sm px-3.5 text-label-sm no-underline transition-colors duration-180 ease-state focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
    on ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:text-foreground",
  );
}
