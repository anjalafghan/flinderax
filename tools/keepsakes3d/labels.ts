// Prints labels/*.html (receipts, signs) to out/labels/*.png for the 3D pieces. The page's own size is the picture's size.
import { chromium } from "@playwright/test";
import { mkdirSync, readdirSync } from "node:fs";
import { join } from "node:path";
const here = import.meta.dir;
mkdirSync(join(here, "out/labels"), { recursive: true });
const browser = await chromium.launch();
for (const f of readdirSync(join(here, "labels")).filter((f) => f.endsWith(".html"))) {
  const page = await browser.newPage({ deviceScaleFactor: 2 });
  await page.goto("file://" + join(here, "labels", f));
  await page.evaluate(() => document.fonts.ready);
  await page.locator("body").screenshot({ path: join(here, "out/labels", f.replace(".html", ".png")) });
  await page.close();
}
await browser.close();
