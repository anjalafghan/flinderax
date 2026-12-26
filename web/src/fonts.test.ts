import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";

import { JAR_FONTS } from "./joy/jar/early";

const FOLDERS: Record<string, string> = { fonts: "fonts", "joy-fonts": "joy/fonts" };
/** Where a font's address in the css or a preload is kept in the source. */
const source = (url: string) => {
  const m = /(joy-fonts|(?:^|\/)fonts)\/([^/]+)$/.exec(url)!;
  return m[2]!;
};
const file = (sheet: string, url: string) =>
  path.join(import.meta.dir, sheet.startsWith("joy/") || url.includes("joy-fonts") ? FOLDERS["joy-fonts"]! : FOLDERS.fonts!, source(url));

const isFont = (at: string) => existsSync(at) && readFileSync(at).subarray(0, 4).toString("latin1") === "wOF2";

describe("the fonts the app names are shipped with it", () => {
  for (const sheet of ["index.css", "joy/styles/tokens.css", "joy/styles/scenes.css"])
    test(sheet, () => {
      const css = readFileSync(path.join(import.meta.dir, sheet), "utf8");
      const urls = [...css.matchAll(/@font-face\s*\{[^}]*url\("([^"]+)"\)/g)].map((m) => m[1]!);
      expect(urls.length).toBeGreaterThan(0);
      expect(urls.filter((u) => !isFont(file(sheet, u)))).toEqual([]);
    });

  test("the jar's preloads", () => {
    expect(JAR_FONTS.filter((u) => !isFont(file("", u)))).toEqual([]);
  });
});
