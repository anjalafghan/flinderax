import { cn } from "@/utils/cn";

/**
 * Buttons, in Apple's four weights:
 * - default: filled with the tint, for the one thing a screen is for;
 * - secondary / outline: a grey fill with tinted text, for everything beside it;
 * - ghost: plain tinted text that fills on hover;
 * - destructive: filled red, only where something is lost.
 */
const VARIANT = {
  default: "bg-tint text-primary-foreground hover:brightness-110",
  destructive: "bg-destructive text-destructive-foreground hover:brightness-110",
  outline: "bg-fill text-tint hover:bg-fill/80",
  secondary: "bg-fill text-tint hover:bg-fill/80",
  ghost: "text-tint hover:bg-fill",
  link: "h-auto px-0 text-tint underline-offset-4 hover:underline",
} as const;

const SIZE = {
  default: "h-11 px-5 text-[15px]",
  sm: "h-9 px-4 text-[15px] max-md:h-11",
  lg: "h-[50px] px-7 text-[17px]",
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

