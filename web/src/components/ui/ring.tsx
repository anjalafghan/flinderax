import { useEffect, useState, type ReactNode } from "react";

import { AnimatedCircularProgressBar } from "@/components/ui/animated-circular-progress-bar";
import { cn } from "@/utils/cn";

/**
 * A progress ring: Magic UI's Animated Circular Progress Bar, as shipped. It starts empty and fills
 * to `value` (0 to 100) once on arrival, then glides on every change. What sits in the middle is
 * ours (`children`) instead of the bare percentage; `label` names the drawing for screen readers.
 */
export function Ring({
  value,
  size = 56,
  color = "hsl(var(--tint))",
  track = "hsl(var(--fill))",
  label,
  children,
  className,
}: {
  value: number;
  size?: number;
  color?: string;
  track?: string;
  label?: string;
  children?: ReactNode;
  className?: string;
}) {
  const [shown, setShown] = useState(0);
  useEffect(() => {
    const id = requestAnimationFrame(() => setShown(Math.max(0, Math.min(100, value))));
    return () => cancelAnimationFrame(id);
  }, [value]);

  return (
    <div
      role={label ? "img" : undefined}
      aria-label={label}
      className={cn("relative shrink-0 text-[13px] font-semibold", className)}
      style={{ width: size, height: size }}
    >
      <AnimatedCircularProgressBar
        value={shown}
        gaugePrimaryColor={color}
        gaugeSecondaryColor={track}
        className="size-full [&>span]:hidden"
      />
      {children && (
        <span aria-hidden={label ? true : undefined} className="absolute inset-0 grid place-items-center">
          {children}
        </span>
      )}
    </div>
  );
}
