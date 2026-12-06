import { useEffect, useState, type ReactNode } from "react";

import { Highlighter } from "@/components/ui/highlighter";
import { NumberTicker } from "@/components/magicui/number-ticker";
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

/**
 * A rupee figure that rolls into place. Screen readers and tests get the settled value; the rolling
 * digits are only drawn.
 */
export function Figure({
  paise,
  format,
  className,
}: {
  paise: number;
  format: (paise: number) => string;
  className?: string;
}) {
  return (
    <span className={cn("font-rounded", className)}>
      <span className="sr-only">{format(paise)}</span>
      <NumberTicker aria-hidden value={paise} format={(n) => format(Math.round(n))} />
    </span>
  );
}

/** The app's tint, resolved: rough-notation draws in SVG attributes, which can't read CSS variables. */
function useTintColour(alpha: number): string {
  const [colour, setColour] = useState(`rgba(120, 150, 110, ${alpha})`);
  useEffect(() => {
    const read = () => {
      const v = getComputedStyle(document.documentElement)
        .getPropertyValue("--tint")
        .trim();
      if (v) setColour(`hsl(${v.replace(/\s+/g, " ")} / ${alpha})`);
    };
    read();
    // The theme toggler flips a class on <html>; read the tint again when it does.
    if (typeof MutationObserver === "undefined") return;
    const mo = new MutationObserver(read);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
    return () => mo.disconnect();
  }, [alpha]);
  return colour;
}

/** A marker stroke under the figure that matters most in a sentence, drawn once when the page opens. */
export function Mark({ children }: { children: ReactNode }) {
  const colour = useTintColour(0.45);
  // rough-notation puts its drawing in the parent element; a positioned wrapper keeps it on the
  // figure when the layout around the sentence moves.
  return (
    <span className="relative inline-block">
      <Highlighter action="highlight" color={colour} padding={3} iterations={1}>
        <span className="font-medium text-foreground">{children}</span>
      </Highlighter>
    </span>
  );
}
