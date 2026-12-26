// The Dates code, loaded once: by the route when it is opened, or ahead of time when the app is
// idle after its first paint or a finger or pointer reaches Us (item 8).
export const loadDates = () => import("./DatesApp");

/** The phone asks for less data, or the line is very slow (Android says so; an iPhone says nothing). */
function sparing(): boolean {
  const line = (navigator as { connection?: { saveData?: boolean; effectiveType?: string } }).connection;
  return !!line && (line.saveData === true || /2g/.test(line.effectiveType ?? ""));
}

/**
 * Fetches the code of `places` one after another, then Dates (the biggest), once the page has all it
 * asked for: the two never share a slow line. Returns a cancel.
 */
export function preloadWhenQuiet(busy: () => boolean, places: (() => Promise<unknown>)[]): () => void {
  if (sparing()) return () => {};
  let loading = false;
  const timer = setInterval(() => {
    if (loading || busy() || document.hidden) return;
    const next = places.shift();
    if (next) {
      loading = true;
      return void next()
        .catch(() => {})
        .finally(() => (loading = false));
    }
    clearInterval(timer);
    preloadDates();
  }, 1000);
  return () => clearInterval(timer);
}

let started = false;
export function preloadDates(): void {
  if (started) return;
  started = true;
  void loadDates().catch(() => {
    started = false;
  });
}
