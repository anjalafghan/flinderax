import { useSyncExternalStore } from "react";

function subscribe(onChange: () => void) {
  const obs = new MutationObserver(onChange);
  obs.observe(document.documentElement, { attributes: true, attributeFilter: ["class", "style"] });
  return () => obs.disconnect();
}

/**
 * A theme token (an HSL triple like `--muted-foreground`) as a concrete `hsl(...)` colour, kept in step
 * with the light/dark switch. For canvases (Magic UI Flickering Grid) that can't read CSS variables.
 */
export function useThemeColor(token: string, alpha = 1): string {
  return useSyncExternalStore(
    subscribe,
    () => {
      const v = getComputedStyle(document.documentElement).getPropertyValue(token).trim();
      return v ? `hsl(${v} / ${alpha})` : "hsl(0 0% 50%)";
    },
    () => "hsl(0 0% 50%)",
  );
}
