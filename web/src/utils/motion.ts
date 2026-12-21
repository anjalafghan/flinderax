/**
 * Whether to hold animations still. joy always animates: its owners asked for every animation to
 * play, whatever the system's reduce-motion setting (2026-12-06). Every motion check in the app goes
 * through here, so honouring the setting again is a one-line change.
 */
export function prefersReducedMotion(): boolean {
  return false;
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
