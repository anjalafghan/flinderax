// The jar's first answer, asked for as soon as the Dates code loads rather than after the couple
// check and the first render (item 8). Pure apart from the fetch it is given, so it is unit tested.

/** An early answer older than this is not used: the jar may have changed since. */
const FRESH_MS = 10_000;

/**
 * `take()` for the jar page's first load: on the jar's own page (`now` true) the fetch starts
 * here, at once, and the first `take()` gets that answer, once. Every later `take()` (a reload, a
 * second visit), an early answer that failed or one older than FRESH_MS, asks afresh.
 */
export function makeEarly<T>(fetch: () => Promise<T>, now: boolean, clock: () => number = Date.now): () => Promise<T> {
  const at = clock();
  // A failure here only means the load asks again (and is never left unhandled).
  let early: Promise<T | null> | null = now ? fetch().catch(() => null) : null;
  return () => {
    const mine = early;
    early = null;
    if (!mine || clock() - at >= FRESH_MS) return fetch();
    return mine.then((v) => (v === null ? fetch() : (v as T)));
  };
}

/** True on the jar itself (not another Dates page, not a preload from elsewhere). */
export const onJarPage = (): boolean =>
  typeof location !== "undefined" && /^\/joy\/?$/.test(location.pathname) && location.hash !== "#middle";

/** The fonts the jar draws its first words in, fetched while the code and data load. */
const JAR_FONTS = ["/joy-fonts/chewy-latin-400-normal.woff2", "/joy-fonts/sniglet-latin-800-normal.woff2", "/joy-fonts/sniglet-latin-400-normal.woff2"];

export function preloadJarFonts(): void {
  if (typeof document === "undefined") return;
  for (const href of JAR_FONTS) {
    if (document.head.querySelector(`link[rel="preload"][href="${href}"]`)) continue;
    const link = document.createElement("link");
    link.rel = "preload";
    link.as = "font";
    link.type = "font/woff2";
    link.crossOrigin = "anonymous";
    link.href = href;
    document.head.appendChild(link);
  }
}
