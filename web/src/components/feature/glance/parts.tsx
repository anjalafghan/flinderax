import type { ReactNode } from "react";

import { cn } from "@/utils/cn";

/** A thin progress line under a figure: the share filled, in the colour given. */
export function Meter({
  value,
  color = "hsl(var(--tint))",
  className,
}: {
  /** 0-100. */
  value: number;
  color?: string;
  className?: string;
}) {
  return (
    <div
      aria-hidden
      className={cn("h-1.5 w-full overflow-hidden rounded-full bg-fill", className)}
    >
      <div
        className="h-full rounded-full transition-[width] duration-700 ease-out"
        style={{ width: `${Math.max(0, Math.min(100, value))}%`, background: color }}
      />
    </div>
  );
}

/** A small pill naming a state or a kind ("On track", "Needs", "Life plan"). */
export function Tag({
  tone = "quiet",
  children,
  className,
}: {
  tone?: "good" | "warn" | "over" | "quiet" | "tint";
  children: ReactNode;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center rounded-full px-2.5 py-0.5 text-[12px] font-semibold leading-4",
        tone === "tint" ? "bg-brand-tint text-brand-ink" : `tone-${tone}`,
        className,
      )}
    >
      {children}
    </span>
  );
}

/** A rupee figure in the metric face. */
export function Figure({
  paise,
  format,
  className,
}: {
  paise: number;
  format: (paise: number) => string;
  className?: string;
}) {
  return <span className={cn("font-rounded", className)}>{format(paise)}</span>;
}

/** The figure that matters most in a sentence, set in the ink. */
export function Mark({ children }: { children: ReactNode }) {
  return <span className="font-semibold text-foreground">{children}</span>;
}
