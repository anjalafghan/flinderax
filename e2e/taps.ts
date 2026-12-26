import type { Locator, Page } from "@playwright/test";

/** What the owner asked for: everything is open, and a slip or a payment saved, by this tap. */
export const LIMIT = 3;

/**
 * Counts taps on tabs, buttons, links and rows, Save included. Typing, scrolling and choosing values
 * inside an open form are not taps (docs/superpowers/specs/2026-12-24-three-taps-and-fonts-design.md).
 */
export function tapper(page: Page) {
  let taps = 0;
  return {
    async tap(l: Locator) {
      if (l.page() !== page) throw new Error("A tap must be on the page being measured");
      await l.click();
      taps += 1;
    },
    count: () => taps,
    reset() {
      taps = 0;
    },
  };
}
