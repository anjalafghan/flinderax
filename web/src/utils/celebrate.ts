// Which milestones have been celebrated on this device, so each gets its confetti once. The burst
// itself is Magic UI's Confetti (components/ui/confetti), drawn by components/feature/Milestone.
import { useEffect, useState } from "react";

const SEEN = "joy.milestones";

function seen(): Set<string> {
  try {
    return new Set(JSON.parse(localStorage.getItem(SEEN) ?? "[]") as string[]);
  } catch {
    return new Set();
  }
}

/** The app's own colours, read from the theme so confetti matches light and night. */
export function themeColors(): string[] {
  const css = getComputedStyle(document.documentElement);
  const picked = ["--tint", "--wheat", "--sys-orange", "--sys-pink", "--sys-blue", "--sys-green"]
    .map((v) => css.getPropertyValue(v).trim())
    .filter(Boolean)
    .map((raw) => `hsl(${raw.split("/")[0].trim()})`);
  return picked.length ? picked : ["#546845", "#B38D5B", "#E9C46A"];
}

/**
 * True for the moment a milestone should be celebrated: the first time `key` is reached on this
 * device, never again. `key` names the milestone ("goal:abc:done"); pass `reached` once it is.
 */
export function useMilestone(key: string | null | undefined, reached: boolean): boolean {
  const [firing, setFiring] = useState(false);
  useEffect(() => {
    if (!key || !reached || seen().has(key)) return;
    // Marked inside the timer, so a mount that is undone at once (StrictMode) doesn't use it up.
    const t = setTimeout(() => {
      const done = seen();
      if (done.has(key)) return;
      done.add(key);
      try {
        localStorage.setItem(SEEN, JSON.stringify([...done].slice(-200)));
      } catch {
        /* Private mode: celebrate anyway, it just may repeat. */
      }
      setFiring(true);
    }, 350);
    return () => clearTimeout(t);
  }, [key, reached]);
  return firing;
}

/** The kept-dates counts worth a moment: the first, then 5, 10, 25, 50, 100. */
export function keptMilestone(kept: number): string | null {
  const hit = [100, 50, 25, 10, 5, 1].find((n) => kept >= n);
  return hit ? `kept:${hit}` : null;
}
