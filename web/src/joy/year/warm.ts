// Photos fetched before they are looked at, a few at a time, and held on to: a page that turns up already has
// its pictures. The small copies come first, so there is always something to see on a slow line.
import { thumbOf } from "../photo";

const AT_ONCE = 3;
/** Holding the picture itself keeps the browser from letting go of it. */
const kept = new Map<string, HTMLImageElement>();
const waiting: string[] = [];
let going = 0;

function next() {
  while (going < AT_ONCE) {
    const url = waiting.shift();
    if (!url) return;
    going++;
    const img = new Image();
    kept.set(url, img);
    const done = () => {
      going--;
      next();
    };
    img.onload = done;
    // Not there this time: it is asked for again when it is shown.
    img.onerror = () => {
      kept.delete(url);
      done();
    };
    img.src = url;
  }
}

/** Fetches these before anything asked for earlier, in the order given. */
export function warm(urls: string[]): void {
  if (typeof Image !== "function") return;
  const fresh = [...new Set(urls)].filter((u) => u && !kept.has(u));
  if (fresh.length === 0) return;
  const rest = waiting.filter((u) => !fresh.includes(u));
  waiting.length = 0;
  waiting.push(...fresh, ...rest);
  next();
}

/** The small copy under a photo until the photo itself is there. */
export const under = (url: string): React.CSSProperties => ({ backgroundImage: `url("${thumbOf(url)}")`, backgroundSize: "cover", backgroundPosition: "center" });
