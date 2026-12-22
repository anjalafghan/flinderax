import { cn } from "@/utils/cn";

/** The section-tinted shimmer: a wash of the tab's colour with a brighter band sweeping across. */
const SHIMMER =
  "rounded-2xl animate-pulse bg-muted";

/**
 * A shimmering block in the section's colour. Give it a `label` when it stands in for a whole card,
 * so it is announced as loading; without one it is hidden from assistive tech.
 */
export function Skeleton({
  className,
  width,
  label,
}: {
  className?: string;
  width?: number;
  label?: string;
}) {
  return (
    <div
      aria-hidden={label ? undefined : true}
      aria-label={label}
      aria-busy={label ? true : undefined}
      style={width ? { width } : undefined}
      className={cn(SHIMMER, className)}
    />
  );
}

/**
 * What a page looks like before it arrives: a title and its first cards, in the places the real ones
 * take, under the shell's own menus (which stay). It waits 180ms before showing, so a page that loads
 * at once never flashes it.
 */
export function PageSkeleton() {
  return (
    <main className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <CardsSkeleton />
    </main>
  );
}

/** The outlines of a page's first cards, announced once. */
export function CardsSkeleton({ label = "Loading", rows = [2, 4, 3] }: { label?: string; rows?: number[] }) {
  return (
    <div role="status" aria-busy="true" aria-label={label} className="flex flex-col gap-4">
      {rows.map((n, i) => (
        <PanelSkeleton key={i} rows={n} label={null} />
      ))}
    </div>
  );
}

/**
 * A card's outline while its figures load: a title, then `rows` lines, in the place the real card
 * takes. Announced as `label` ("Loading payments"), or not at all (null) when something around it is. It waits 180ms, so a fast page never
 * flashes it.
 */
export function PanelSkeleton({ rows = 3, label = "Loading", className }: { rows?: number; label?: string | null; className?: string }) {
  return (
    <div
      {...(label === null ? { "aria-hidden": true } : { role: "status", "aria-busy": true, "aria-label": label })}
      className={cn("flex flex-col gap-4 rounded-card border border-separator bg-card p-4 [animation:skeleton-in_.25s_ease_.18s_both] md:p-6", className)}
    >
      <Skeleton className="h-5 w-40 rounded-pill" />
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="flex items-center justify-between gap-4">
          <div className="flex min-w-0 flex-1 flex-col gap-1.5">
            <Skeleton className={cn("h-4 rounded-pill", i % 2 ? "w-1/2" : "w-2/3")} />
            <Skeleton className="h-3 w-1/3 rounded-pill" />
          </div>
          <Skeleton className="h-4 w-16 rounded-pill" />
        </div>
      ))}
    </div>
  );
}
