import { expect, test } from "./fixtures";
import { register, startJar, uniqueName } from "./helpers";

// The year as a book (web/src/joy/year/book/), reached from Today by taps only. On a phone it is a flip
// pad, one page at a time; wide, it lies open on two. Dates are put in as days we already had.

const pad = (n: number) => String(n).padStart(2, "0");

for (const [size, viewport] of [["a phone", { width: 375, height: 812 }], ["a wide screen", { width: 1280, height: 900 }]] as const)
  test(`the year book opens, turns to a month, and a date can be picked up on ${size}`, async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.setViewportSize(viewport);
    await register(page, uniqueName("book"));
    await startJar(page);
    // The first of this month is always in the past, or today.
    const now = new Date();
    const on = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-01`;
    const month = now.toLocaleString("en-GB", { month: "long" });
    for (const title of ["Cat café", "Paper lantern walk"]) {
      const r = await page.request.post("/api/dates/history/custom", { data: { title, on, place: "", note: "", setting: "" }, headers: { "X-Joy": "1" } });
      expect(r.ok(), await r.text()).toBe(true);
    }

    await page.goto("/");
    await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Us", exact: true }).click();
    await page.getByRole("navigation", { name: "Us pages" }).or(page.getByRole("navigation", { name: "Main" })).getByRole("link", { name: "Calendar" }).first().click();
    await page.getByRole("link", { name: "Year so far" }).click();

    // The cover is shut when you arrive, and opens at a tap or by itself.
    const book = page.locator(".bk");
    await expect(book).toBeVisible();
    await page.getByRole("button", { name: /^Open the book of/ }).click({ force: true, timeout: 2_000 }).catch(() => {});
    await expect(book).toHaveClass(/is-open/);

    await page.getByRole("button", { name: new RegExp(`^${month}: 2 dates`) }).click();
    await expect(book).toHaveClass(/is-up/);
    // What was tapped is what opens: the pages around it must not get in the way.
    const date = page.getByRole("button", { name: /^Cat café, .*Pick it up/ });
    const box = (await date.boundingBox())!;
    expect(box.height).toBeGreaterThanOrEqual(44);
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    const held = page.getByRole("dialog", { name: /^Cat café/ });
    await expect(held.getByRole("heading", { name: "Cat café" })).toBeVisible();
    await held.getByRole("button", { name: "Put it back" }).click();
    await expect(held).toHaveCount(0);

    // Its month's page, and back to the book where it was left.
    await page.getByRole("link", { name: new RegExp(`^Everything from ${month}`) }).click();
    await expect(page).toHaveURL(/\/joy\/year\/\d{4}\/\d+$/);
    await page.getByRole("link", { name: /^← Our|Our \d{4}/ }).first().click();
    await expect(page.getByRole("button", { name: new RegExp(`^${month}: 2 dates`) })).toHaveAttribute("aria-current", "page");

    // Nothing runs off the side, and the jar can be shaken.
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    await page.getByRole("button", { name: /^Shake the jar/ }).click();
    expect(errors).toEqual([]);
  });
