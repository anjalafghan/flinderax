/** True when the person has asked their system for less motion. */
export function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

/** The feel of a win: a double tap on phones that can vibrate. Nothing flies across the screen. */
export function success(): void {
  if (prefersReducedMotion()) return;
  try {
    navigator.vibrate?.([10, 60, 16]);
  } catch {
    // Not supported: nothing to do.
  }
}

/** A tiny tick on phones that support it, for presses that matter. */
export function tick(ms = 8): void {
  if (prefersReducedMotion()) return;
  try {
    navigator.vibrate?.(ms);
  } catch {
    // Not supported: nothing to do.
  }
}
