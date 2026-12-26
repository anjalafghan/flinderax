import type { Page } from "@playwright/test";

import { expect, test } from "./fixtures";
import { seedGold } from "./gold";
import { register, startJar, uniqueName, writeSlip } from "./helpers";

// The fonts of docs/design.md, as the browser really draws them.

/** The first font of an element's list. */
const face = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => getComputedStyle(el).fontFamily.split(",")[0]!.replace(/["']/g, ""));

/** Widths of texts set like an element with these classes, at 100px so a difference shows. */
const widths = (page: Page, className: string, texts: string[]) =>
  page.evaluate(
    async ([cls, all]) => {
      await document.fonts.ready;
      const box = document.createElement("span");
      box.className = cls as string;
      box.style.cssText = "position:absolute;white-space:pre;font-size:100px;letter-spacing:0";
      document.body.append(box);
      const out: number[] = [];
      for (const t of all as string[]) {
        box.textContent = t;
        const css = getComputedStyle(box);
        await document.fonts.load(`${css.fontWeight} 100px ${css.fontFamily}`, t);
        out.push(Math.round(box.getBoundingClientRect().width));
      }
      box.remove();
      return out;
    },
    [className, texts] as const,
  );

test("headings are Outfit, text is Poppins, amounts line up and ₹ is Poppins", async ({ page }) => {
  await register(page, uniqueName("fonts"));
  await seedGold(page.request);
  await page.goto("/money/budget");
  await expect(page.getByRole("heading", { name: "Budget", level: 1 })).toBeVisible();
  expect(await face(page, "main h1")).toBe("Outfit");
  expect(await face(page, "body")).toBe("Poppins");
  expect(await face(page, ".text-label-sm:not(.font-sans):not(.font-mono)")).toBe("Josefin Sans");

  for (const amount of ["font-mono tabular-nums", "font-metric"]) {
    const digits = await widths(page, amount, [..."0123456789"].map((d) => d.repeat(10)));
    expect(new Set(digits).size, `${amount}: ${digits}`).toBe(1);
  }
  const loaded = await page.evaluate(() =>
    Promise.all(['600 20px "Poppins"', '600 20px "Outfit"', '600 13px "Josefin Sans"'].map((f) => document.fonts.load(f, "₹1").then((x) => x.length))),
  );
  expect(loaded).toEqual([1, 1, 1]);
  const [amount] = await widths(page, "font-mono font-semibold", ["₹₹₹₹"]);
  const [poppins] = await widths(page, "font-sans font-semibold", ["₹₹₹₹"]);
  expect(amount).toBe(poppins);
});

test("the jar: Chewy titles, Fredoka notes, amounts in Outfit", async ({ page }) => {
  await register(page, uniqueName("fontsjar"));
  await startJar(page);
  await writeSlip(page, "A walk by the sea", "800");
  await page.goto("/joy/slips");
  await expect(page.getByText("A walk by the sea")).toBeVisible();
  expect(await face(page, ".joy h1")).toBe("Chewy");
  const all = await page.evaluate(() => [...new Set([...document.querySelectorAll(".joy *")].map((e) => getComputedStyle(e).fontFamily.split(",")[0]!.replace(/["']/g, "")))]);
  expect(all).toContain("Fredoka");
  expect(all.filter((f) => !["Chewy", "Fredoka", "Poppins", "Outfit", "Josefin Sans"].includes(f))).toEqual([]);
});

// One test a place, side by side: together they are the slowest walk here.
const PAGES = {
  "Today and Me": ["/", "/me", "/me/settings", "/me/week", "/me/treats", "/me/health", "/me/review"],
  "Money's tabs": ["/money", "/money/transactions", "/money/cards", "/money/accounts", "/money/budget"],
  "Money's other pages": ["/money/transactions/payees", "/money/fixed", "/money/goals", "/money/plan", "/money/planning"],
  "the jar": ["/joy", "/joy/slips", "/joy/slips/new", "/joy/kept", "/joy/museum"],
  "the rest of Us": ["/joy/calendar", "/joy/regulars", "/joy/middle", "/joy/year", "/people"],
};
for (const [place, paths] of Object.entries(PAGES))
  test(`no page is wider than a phone: ${place}`, async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 812 });
    await register(page, uniqueName("fontswide"));
    await seedGold(page.request);
    await startJar(page);
    const wide: string[] = [];
    for (const path of paths) {
      await page.goto(path);
      await expect(page.locator("#main")).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      if (over > 0) wide.push(`${path} by ${over}px`);
    }
    expect(wide).toEqual([]);
  });
