// The building blocks of the joy design system (docs/design.md), named after the mockups' own classes:
// a bordered card, an uppercase label, a section heading with a note, an outlined pill, a tonal chip and
// a thin bar. Pages compose these rather than restyling by hand.
import type { ComponentPropsWithoutRef, ReactNode } from "react";
import { Link } from "react-router-dom";

import { useFrom } from "@/motion/useFrom";
import { cn } from "@/utils/cn";
import { ACCENT, type Accent } from "@/components/ui/accent";

export type { Accent };

/** `rounded-card bg-card border border-line p-6`: the bento card. 16px padding on a phone. */
export function Panel({
  as: Tag = "section",
  className,
  children,
  ...rest
}: { as?: "section" | "div" | "article" | "li" } & ComponentPropsWithoutRef<"section">) {
  return (
    <Tag className={cn("relative rounded-card border border-separator bg-card p-4 md:p-6", className)} {...rest}>
      {children}
    </Tag>
  );
}

/**
 * A 12px semibold label. Uppercase and tracked by default ("SPEND FORECAST · 23 DAYS"); with `dot` it
 * is led by a 6px accent dot ("● NET WORTH"); `plain` keeps the words' own case ("● Money").
 */
export function Eyebrow({
  dot,
  plain,
  className,
  children,
  id,
}: {
  dot?: Accent;
  plain?: boolean;
  className?: string;
  children: ReactNode;
  id?: string;
}) {
  return (
    <p
      id={id}
      className={cn(
        "m-0 inline-flex items-center gap-1.5 text-label-sm text-muted-foreground",
        !plain && "uppercase tracking-wider",
        className,
      )}
    >
      {dot && <span aria-hidden className={cn("h-1.5 w-1.5 shrink-0 rounded-pill", ACCENT[dot])} />}
      {children}
    </p>
  );
}

/** A section's heading row: the title (section-title) and a quiet note on the right. */
export function SectionHead({
  id,
  title,
  note,
  as: Tag = "h2",
  className,
}: {
  id?: string;
  title: ReactNode;
  note?: ReactNode;
  as?: "h2" | "h3";
  className?: string;
}) {
  return (
    <div className={cn("flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1", className)}>
      <Tag id={id} className="m-0 text-section-title text-foreground">
        {title}
      </Tag>
      {note != null && <span className="shrink-0 text-label-sm text-muted-foreground">{note}</span>}
    </div>
  );
}

/** The outlined pill: card surface, a 1px border in the ink, 12px semibold. */
export const pillClass =
  "inline-flex min-h-11 shrink-0 items-center md:min-h-8 justify-center gap-1.5 rounded-pill border border-foreground bg-card px-3.5 font-sans text-label-sm text-foreground no-underline transition-colors duration-180 ease-state hover:bg-raised disabled:opacity-60";

/** An outlined pill that goes somewhere ("Open Money", "See the working"). */
export function PillLink({ to, className, children }: { to: string; className?: string; children: ReactNode }) {
  return (
    <Link to={to} viewTransition className={cn(pillClass, className)}>
      {children}
    </Link>
  );
}

/** The one way back from a page to the one above it, always first on the page: "← Budget". */
export function BackLink({ to, children }: { to: string; children: string }) {
  return (
    <Link to={to} viewTransition className="inline-flex min-h-11 items-center gap-1.5 self-start text-label-md text-muted-foreground no-underline hover:text-foreground">
      <span aria-hidden>←</span> {children}
    </Link>
  );
}

/** A KPI card: a dotted eyebrow, one big figure, a quiet line under it. */
export function Kpi({
  label,
  dot,
  value,
  note,
  noteClass,
  className,
}: {
  label: ReactNode;
  dot?: Accent;
  value: ReactNode;
  note?: ReactNode;
  noteClass?: string;
  className?: string;
}) {
  return (
    <div className={cn("flex h-full min-w-0 flex-col justify-start gap-1.5 rounded-card border border-separator bg-card p-4 md:justify-between md:gap-2 md:p-5", className)}>
      <Eyebrow dot={dot} className="max-md:text-[11px] max-md:tracking-wide">{label}</Eyebrow>
      <p className="m-0 font-metric text-section-title font-bold tabular-nums text-foreground md:text-metric-xl">{value}</p>
      {note != null && <p className={cn("m-0 text-body-sm text-muted-foreground", noteClass)}>{note}</p>}
    </div>
  );
}

/** The tonal chips: monochrome surfaces (white on dark, black on light) for dates and short tags. */
const SHADE = {
  1: "bg-shade-1 text-on-shade",
  2: "bg-shade-2 text-on-shade",
  3: "bg-shade-3 text-on-shade",
  4: "bg-shade-4 text-on-shade",
  raised: "border border-separator bg-raised text-foreground",
} as const;

/** A small mono tag: "10 Dec · ₹25,000", "4 slips · ₹15,370 left". */
export function Chip({
  shade = "raised",
  className,
  children,
}: {
  shade?: keyof typeof SHADE;
  className?: string;
  children: ReactNode;
}) {
  return (
    <span className={cn("inline-flex items-center gap-1.5 rounded-pill px-2.5 py-1 font-mono text-label-sm tabular-nums", SHADE[shade], className)}>
      {children}
    </span>
  );
}

/** A thin bar of `pct` percent in an accent colour on the elevated track. */
export function Bar({
  pct,
  accent = "ink",
  className,
  track = "bg-raised",
  id,
}: {
  pct: number;
  accent?: Accent;
  className?: string;
  track?: string;
  /** Names the bar, so it moves from where it was when last on screen. */
  id?: string;
}) {
  const w = useFrom(id, Math.max(0, Math.min(100, pct)));
  return (
    <span aria-hidden className={cn("block h-1.5 overflow-hidden rounded-pill", track, className)}>
      <span className={cn("slide-to block h-full rounded-pill", ACCENT[accent])} style={{ width: `${w}%` }} />
    </span>
  );
}
