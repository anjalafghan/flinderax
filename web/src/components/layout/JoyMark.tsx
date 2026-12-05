import { cn } from "@/utils/cn";

/** joy's app icon: two sage leaves on a tinted square, the way it sits on a home screen. */
export function JoyMark({ className }: { className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "inline-flex shrink-0 items-center justify-center bg-tint shadow-[inset_0_0.5px_0_rgb(255_255_255/0.25)]",
        className,
      )}
    >
      <svg viewBox="0 0 32 32" className="h-[62%] w-[62%]">
        <path d="M16 27c0-9 4-15 11-18-1 9-5 15-11 18Z" fill="hsl(var(--primary-foreground))" />
        <path d="M16 27c0-8-3-13-10-16 0 8 4 13 10 16Z" fill="hsl(var(--primary-foreground))" opacity=".6" />
      </svg>
    </span>
  );
}
