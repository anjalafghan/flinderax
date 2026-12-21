import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

// S2-R36: the earmark bar draws up to four shades side by side, so each theme's four shade tokens
// must be clearly separate lightness steps (monochrome: hue and saturation 0).
const css = readFileSync(join(import.meta.dir, "..", "index.css"), "utf8");

function shades(selector: ":root" | ".dark"): number[] {
  const start = css.indexOf(`  ${selector} {`);
  const block = css.slice(start, css.indexOf("\n  }", start));
  return [1, 2, 3, 4].map((n) => {
    const m = new RegExp(`--shade-${n}:\\s*0 0% (\\d+(?:\\.\\d+)?)%;`).exec(block);
    if (!m) throw new Error(`no monochrome --shade-${n} in ${selector}`);
    return Number(m[1]);
  });
}

describe("shade tokens", () => {
  for (const theme of [":root", ".dark"] as const) {
    test(`${theme}: four lightness steps at least 10 points apart`, () => {
      const l = [...shades(theme)].sort((a, b) => a - b);
      for (let i = 1; i < l.length; i++) expect(l[i]! - l[i - 1]!).toBeGreaterThanOrEqual(10);
    });
  }
});
