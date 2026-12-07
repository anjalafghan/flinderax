import { useQuery } from "@tanstack/react-query";

import { getKept, keptKey } from "@/joy/kept/api";

/**
 * The couple's latest kept date with a photo, for the Today hero's backdrop. Sealed surprises are
 * skipped (their photos are not the viewer's to see). Null until there is one, and for anyone not in Dates.
 */
export function useHeroPhoto(enabled: boolean): HeroPhoto | null {
  const { data } = useQuery({ queryKey: keptKey, queryFn: getKept, enabled, retry: false, staleTime: 5 * 60_000, select: latestPhoto });
  return enabled ? (data ?? null) : null;
}

type HeroPhoto = { url: string; title: string };

// A stable function, so the query runs it once per fetch rather than on every render.
function latestPhoto(kept: Awaited<ReturnType<typeof getKept>>): HeroPhoto | null {
  for (const m of kept.months) {
    const hit = m.items.find((k) => !k.sealed && k.photo_url);
    if (hit?.photo_url) return { url: hit.photo_url, title: hit.title };
  }
  return null;
}
