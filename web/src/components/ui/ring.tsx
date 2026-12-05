import type { ReactNode } from "react";

import { AnimatedCircularProgressBar } from "@/components/magicui/animated-circular-progress-bar";
import { cn } from "@/utils/cn";

/**
 * A progress ring in the manner of Activity rings: `value` from 0 to 100 fills once on arrival
 * (Magic UI's AnimatedCircularProgressBar). Say the number in text too; `label` names the drawing.
 */
export function Ring({
  value,
  size = 56,
  thickness = 12,
  color = "hsl(var(--tint))",
  track = "hsl(var(--fill))",
  label,
  children,
  className,
}: {
  value: number;
  size?: number;
  thickness?: number;
  color?: string;
  track?: string;
  label?: string;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <AnimatedCircularProgressBar
      value={Math.max(0, Math.min(100, value))}
      gaugePrimaryColor={color}
      gaugeSecondaryColor={track}
      thickness={thickness}
      label={label}
      className={cn("shrink-0 text-[13px] font-semibold", className)}
      size={size}
    >
      {children ?? <span />}
    </AnimatedCircularProgressBar>
  );
}
