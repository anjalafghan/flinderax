// The building blocks of the bento look (docs/design.md): a bordered card, an uppercase eyebrow led by an
// accent dot, and an outlined pill link. Pages compose these rather than restyling `glass` by hand.
import type { ComponentPropsWithoutRef, ReactNode } from "react";
import { Link } from "react-router-dom";

import { cn } from "@/utils/cn";
import { ACCENT, type Accent } from "@/components/ui/accent";

export type { Accent };

/** A bordered bento card: 18px radius, a hairline, no shadow. */
export function Panel({
  as: Tag = "section",
  className,
  children,
  ...rest
}: { as?: "section" | "div" | "article" | "li" } & ComponentPropsWithoutRef<"section">) {
  return (
    <Tag className={cn("relative rounded-2xl border border-separator bg-card p-5 md:p-6", className)} {...rest}>
      {children}
    </Tag>
  );
}

/** "● NET WORTH": a 12px uppercase label, optionally led by an accent dot. */
export function Eyebrow({
  dot,
  className,
  children,
  id,
}: {
  dot?: Accent;
  className?: string;
  children: ReactNode;
  id?: string;
}) {
  return (
    <p id={id} className={cn("eyebrow m-0 flex items-center gap-2", className)}>
      {dot && <span aria-hidden className={cn("h-1.5 w-1.5 shrink-0 rounded-full", ACCENT[dot])} />}
      {children}
    </p>
  );
}

/** An outlined pill that goes somewhere ("Open Money", "See the working"). */
export function PillLink({
  to,
  className,
  children,
}: {
  to: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <Link
      to={to}
      viewTransition
      className={cn(
        "inline-flex min-h-8 items-center gap-1.5 rounded-full border border-separator bg-card px-3.5 text-[12px] font-semibold text-foreground no-underline transition-colors hover:border-foreground max-md:min-h-10",
        className,
      )}
    >
      {children}
    </Link>
  );
}

/** A thin bar of `pct` percent in an accent colour on the raised track. */
export function Bar({ pct, accent = "ink", className }: { pct: number; accent?: Accent; className?: string }) {
  const w = Math.max(0, Math.min(100, pct));
  return (
    <span aria-hidden className={cn("block h-1.5 overflow-hidden rounded-full bg-raised", className)}>
      <span className={cn("block h-full rounded-full transition-[width] duration-700", ACCENT[accent])} style={{ width: `${w}%` }} />
    </span>
  );
}
