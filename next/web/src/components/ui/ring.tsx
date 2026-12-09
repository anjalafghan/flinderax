import type { ReactNode } from "react";

import { cn } from "@/utils/cn";

const R = 50;
const C = 2 * Math.PI * R;

/**
 * A progress ring as the design system draws it (docs/design.md): a 10-wide track on a 120 box, the
 * arc in one accent with round ends. `value` is 0 to 100. What sits in the middle is `children`;
 * `label` names the drawing for screen readers.
 */
export function Ring({
  value,
  size,
  color = "hsl(var(--foreground))",
  track = "hsl(var(--separator))",
  label,
  children,
  className,
}: {
  value: number;
  /** Pixels; leave it out to size the ring with `className` (h-24 w-24 md:h-36...). */
  size?: number;
  color?: string;
  track?: string;
  label?: string;
  children?: ReactNode;
  className?: string;
}) {
  const pct = Math.max(0, Math.min(100, value));
  return (
    <div
      role={label ? "img" : undefined}
      aria-label={label}
      className={cn("relative shrink-0 text-[13px] font-semibold", className)}
      style={size ? { width: size, height: size } : undefined}
    >
      <svg viewBox="0 0 120 120" className="h-full w-full -rotate-90" aria-hidden>
        <circle cx="60" cy="60" r={R} fill="none" stroke={track} strokeWidth="10" />
        {pct > 0 && (
          <circle
            cx="60"
            cy="60"
            r={R}
            fill="none"
            stroke={color}
            strokeWidth="10"
            strokeLinecap="round"
            strokeDasharray={`${(pct / 100) * C} ${C}`}
            className="transition-[stroke-dasharray] duration-180 ease-state"
          />
        )}
      </svg>
      {children && (
        <span aria-hidden={label ? true : undefined} className="absolute inset-0 grid place-items-center">
          {children}
        </span>
      )}
    </div>
  );
}
