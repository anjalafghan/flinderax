// The segmented bar of a page's sections (docs/design.md: the current place is inverted).
import { cn } from "@/utils/cn";

/** The segmented bar of a page's sections ("This month · Bills · Goals"): a card strip, the open one inverted. */
export const segBarClass =
  "inline-flex max-w-full items-center gap-1 self-start overflow-x-auto rounded-input border border-separator bg-card p-1";

/** One item of the segmented bar. */
export function segItemClass(on: boolean): string {
  return cn(
    "inline-flex min-h-9 shrink-0 items-center gap-1 whitespace-nowrap rounded-sm px-3.5 text-label-sm no-underline transition-colors duration-180 ease-state focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
    on ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:text-foreground",
  );
}
