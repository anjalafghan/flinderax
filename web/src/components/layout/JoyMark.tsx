import { cn } from "@/utils/cn";

/** joy's mark: two arcs of one circle, ink and grey, on a bordered tile (docs/design.md). */
export function JoyMark({ className }: { className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "inline-flex shrink-0 items-center justify-center border border-separator bg-card",
        className,
      )}
    >
      <svg viewBox="0 0 24 24" fill="none" className="h-[62%] w-[62%]">
        <path
          d="M4 12C4 7.58 7.58 4 12 4c2.76 0 5.21 1.4 6.66 3.53"
          stroke="hsl(var(--foreground))"
          strokeWidth="2.5"
          strokeLinecap="round"
        />
        <path
          d="M20 12c0 4.42-3.58 8-8 8-2.76 0-5.21-1.4-6.66-3.53"
          stroke="hsl(var(--muted-foreground))"
          strokeWidth="2.5"
          strokeLinecap="round"
        />
      </svg>
    </span>
  );
}
