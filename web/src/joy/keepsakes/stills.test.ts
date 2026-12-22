import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, test } from "bun:test";

import { SCENES } from "./scenes.gen";
import { stillSvg, withoutGrain } from "./stills";

const dir = new URL("../../../public/keepsakes/", import.meta.url);
const read = (f: string) => readFileSync(new URL(f, dir), "utf8");
const count = (s: string, re: RegExp) => s.match(re)?.length ?? 0;

describe("every keepsake", () => {
  test("as a picture: its own rules reach it, and nothing in it moves", () => {
    for (const s of SCENES) {
      for (const open of [false, true]) {
        const still = stillSvg(read(s.file), s, open);
        const css = still.match(/<style>[\s\S]*?<\/style>/)?.[0] ?? "";
        expect(css.includes(`.joy .ksc-${s.id} `), s.id).toBe(false);
        expect(/(animation|transition)(-[a-z]+)?:/.test(css), s.id).toBe(false);
        expect(css.includes(".never "), s.id).toBe(!open && read(s.file).includes(`.ksc-${s.id}.open `));
      }
    }
  });

  test("without grain: no noise is left, and only shapes that were nothing but grain are gone", () => {
    expect(readdirSync(dir).length).toBeGreaterThan(300);
    let cleaned = 0;
    for (const s of SCENES) {
      const before = read(s.file);
      const after = withoutGrain(before);
      if (!before.includes("feTurbulence")) {
        expect(after, s.id).toBe(before);
        continue;
      }
      cleaned += 1;
      const ids = [...before.matchAll(/<filter id="([^"]+)"[\s\S]*?<\/filter>/g)].filter((m) => m[0].includes("feTurbulence")).map((m) => m[1]!);
      for (const id of ids) expect(after.includes(`url(#${id})`), s.id).toBe(false);
      // Balanced still, words untouched, and no shape left to fall back to solid black.
      for (const tag of ["path", "rect", "g"]) expect(count(after, new RegExp(`<${tag}[ >]`, "g")), `${s.id} ${tag}`).toBe(count(after, new RegExp(`</${tag}>`, "g")));
      expect(count(after, /<text/g), s.id).toBe(count(before, /<text/g));
      expect(count(before, /<path[ >]/g) - count(after, /<path[ >]/g), s.id).toBeLessThanOrEqual(3);
    }
    expect(cleaned).toBeGreaterThan(20);
  });
});
