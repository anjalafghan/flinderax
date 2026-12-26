import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import path from "node:path";

/** Every place that shows a photo inside a page. The full photo (about 300 KB) is for the viewer, where it fills the screen. */
const PAGES = ["kept/DiaryRow.tsx", "kept/Slip.tsx", "keepsakes/GalleryWalk.tsx", "pages/MonthPage.tsx", "pages/MuseumPage.tsx", "year/book/Held.tsx", "year/book/ScrapPage.tsx"];

test("a photo inside a page asks for one of its smaller copies, never the full one", () => {
  for (const f of PAGES) {
    const src = readFileSync(path.join(import.meta.dir, f), "utf8");
    // Regulars' own nights (n.photo) have no smaller copies.
    const shown = [...src.matchAll(/\b(?:src|url)=\{([^{}]*(?:photo_url|\.photo|\.url)\b[^{}]*)\}/g)].map((m) => m[1]!).filter((x) => !/\bn\.photo\b/.test(x));
    expect(shown.length, f).toBeGreaterThan(0);
    expect(shown.filter((x) => !/^(thumbOf|printOf)\(/.test(x)), f).toEqual([]);
  }
});
