import { Minus, Plus } from "lucide-react";

import { cn } from "@/utils/cn";

interface StepperProps {
  label: string;
  value: number;
  onChange: (n: number) => void;
  min: number;
  max: number;
  /** What to show between the buttons, e.g. "Every 3 months". */
  format: (n: number) => string;
  className?: string;
  /** "round": 44px brand circles. "compact": small bordered squares around a bordered badge. */
  variant?: "round" | "compact";
}

/** A number picked with − and +: two 44px taps instead of a twelve-line dropdown. */
export function Stepper({
  label,
  value,
  onChange,
  min,
  max,
  format,
  className,
  variant = "round",
}: StepperProps) {
  const compact = variant === "compact";
  const btn = compact
    ? "grid h-8 w-8 shrink-0 place-items-center rounded-input border border-separator bg-raised text-foreground transition-colors duration-180 ease-state hover:border-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent-blue disabled:opacity-40 max-md:h-10 max-md:w-10"
    : "inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-full border border-brand/30 bg-brand-tint text-brand-ink transition-[transform,background-color] hover:bg-brand hover:text-brand-fg active:scale-90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40 disabled:hover:bg-brand-tint disabled:hover:text-brand-ink";
  return (
    <div
      role="group"
      aria-label={label}
      className={cn("flex items-center", compact ? "gap-2" : "gap-3", className)}
    >
      <button
        type="button"
        className={btn}
        aria-label={`Fewer: ${label}`}
        disabled={value <= min}
        onClick={() => onChange(value - 1)}
      >
        <Minus className="h-4 w-4" aria-hidden />
      </button>
      <output
        aria-live="polite"
        className={
          compact
            ? "rounded-[6px] border border-separator bg-card px-2.5 py-1 font-metric text-body-sm tabular-nums text-foreground"
            : "min-w-[8.5rem] text-center text-[15px] font-semibold tabular-nums text-brand-ink"
        }
      >
        {format(value)}
      </output>
      <button
        type="button"
        className={btn}
        aria-label={`More: ${label}`}
        disabled={value >= max}
        onClick={() => onChange(value + 1)}
      >
        <Plus className="h-4 w-4" aria-hidden />
      </button>
    </div>
  );
}
