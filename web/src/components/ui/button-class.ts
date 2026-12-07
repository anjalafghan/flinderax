import { cn } from "@/utils/cn";

/**
 * Buttons are pills (docs/design.md):
 * - default: outlined in the ink colour on the card surface, for the main action;
 * - solid: an inverted pill, for the one thing a screen is for;
 * - secondary / outline: a raised chip with a hairline, for everything beside it;
 * - ghost: plain text that fills on hover;
 * - destructive: outlined in red, only where something is lost.
 */
const VARIANT = {
  default: "border border-foreground bg-card text-foreground hover:bg-raised",
  solid: "bg-primary text-primary-foreground hover:opacity-90",
  destructive: "border border-destructive bg-card text-destructive hover:bg-destructive/10",
  outline: "border border-separator bg-raised text-foreground hover:border-foreground",
  secondary: "border border-separator bg-raised text-foreground hover:border-foreground",
  ghost: "text-foreground hover:bg-raised",
  link: "h-auto px-0 text-foreground underline-offset-4 hover:underline",
} as const;

const SIZE = {
  default: "h-10 px-4 text-[13px] max-md:h-11",
  sm: "h-8 px-3.5 text-[12px] max-md:h-10",
  lg: "h-12 px-6 text-[15px]",
  icon: "h-11 w-11",
} as const;

export type ButtonVariant = keyof typeof VARIANT;
export type ButtonSize = keyof typeof SIZE;

/** The same look for a Link or anything else that should read as a button. */
export function buttonClass({
  variant,
  size,
  className,
}: { variant?: ButtonVariant | null; size?: ButtonSize | null; className?: string } = {}) {
  return cn(
    "inline-flex select-none items-center justify-center gap-2 whitespace-nowrap rounded-full font-semibold no-underline transition-[filter,background-color,opacity] disabled:pointer-events-none disabled:opacity-40",
    VARIANT[variant ?? "default"],
    variant === "link" ? "" : SIZE[size ?? "default"],
    className,
  );
}

