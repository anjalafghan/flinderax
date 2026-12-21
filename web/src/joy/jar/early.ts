// The jar's first answer, asked for as soon as the Dates code loads rather than after the couple
// check and the first render (item 8). Pure apart from the fetch it is given, so it is unit tested.

/** An early answer older than this is not used: the jar may have changed since. */
const FRESH_MS = 10_000;

/** Every early answer not taken yet, so a sign-out or sign-in can drop them all (re-review n1). */
const pending = new Set<() => void>();

/** Drops every early answer: called when the signed-in person changes (sign out, sign in). */
export function forgetEarly(): void {
  for (const drop of pending) drop();
}

/** The signed-in session's id (`localStorage.token`), which keys an early answer to its person. */
function currentSession(): string | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage.getItem("token");
  } catch {
    return null;
  }
}

/**
 * `take()` for the jar page's first load: on the jar's own page (`now` true) the fetch starts
 * here, at once, and the first `take()` gets that answer, once, and only for the same session. Every later `take()` (a reload, a
 * second visit), an early answer that failed or one older than FRESH_MS, asks afresh.
 */
export function makeEarly<T>(fetch: () => Promise<T>, now: boolean, clock: () => number = Date.now, session: () => string | null = currentSession): () => Promise<T> {
  const at = clock();
  // The person it was asked for: never given to anyone else (the jar holds sealed surprises).
  const asked = session();
  // A failure here only means the load asks again (and is never left unhandled).
  let early: Promise<T | null> | null = now ? fetch().catch(() => null) : null;
  const drop = () => {
    early = null;
    pending.delete(drop);
  };
  if (early) pending.add(drop);
  return () => {
    const mine = early;
    drop();
    if (!mine || clock() - at >= FRESH_MS || session() !== asked) return fetch();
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
