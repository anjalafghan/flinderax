import { expect, test } from "./fixtures";
import { register, startJar, uniqueName } from "./helpers";

// The year as a scrapbook (web/src/joy/year/book/), reached from Today by taps only. On a phone it is one page
// at a time; wide, it lies open on two. Dates are put in as days we already had.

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
    await expect(book).toHaveClass(/is-still/);

    await page.getByRole("button", { name: new RegExp(`^${month}: 2 dates`) }).click();
    const dates = page.locator(".bk-body > .bk-page").getByRole("button", { name: /Pick it up$/ });
    await expect(dates.first()).toBeVisible();
    await expect(book).toHaveClass(/is-still/);

    // The whole page is in sight between the bars, and a browser bar sliding away does not change its size.
    if (viewport.width < 1000) {
      const paper = page.locator(".bk-body");
      const tall = (await paper.boundingBox())!.height;
      await expect.poll(async () => (await paper.boundingBox())!.y + tall).toBeLessThanOrEqual(viewport.height - 55);
      await page.setViewportSize({ width: viewport.width, height: viewport.height + 80 });
      expect((await paper.boundingBox())!.height).toBe(tall);
      await page.setViewportSize(viewport);
    }

    // The page follows the hand: pulled a little it falls back, pulled across it goes over.
    const sheet = (await page.locator(".bk-body > .bk-page").last().boundingBox())!;
    const pull = async (far: number) => {
      const x = sheet.x + sheet.width - 20;
      const y = sheet.y + sheet.height * 0.8;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x - 40, y - 8, { steps: 4 });
      await expect(page.locator(".cu")).toHaveCount(1);
      await page.mouse.move(x - sheet.width * far, y - 30, { steps: 10 });
      await page.mouse.move(x - sheet.width * far + 1, y - 30);
      await page.waitForTimeout(250);
      await page.mouse.up();
      await expect(page.locator(".cu")).toHaveCount(0);
    };
    const numbers = page.locator(".bk-body > .bk-page .bk-no");
    const before = await numbers.first().textContent();
    // The corner lifts by itself once, a moment after the book opens; wait until the hand has the page to itself.
    await page.waitForTimeout(3_200);
    await pull(0.15);
    await expect(numbers.first()).toHaveText(before!);
    await pull(0.85);
    await expect(numbers.first()).not.toHaveText(before!);
    await page.getByRole("button", { name: "Page before" }).click();
    await expect(numbers.first()).toHaveText(before!);
    await expect(book).toHaveClass(/is-still/);

    // What was tapped is what opens.
    const date = page.locator(".bk-body > .bk-page").getByRole("button", { name: /^Cat café, .*Pick it up/ });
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
    const jar = page.getByRole("button", { name: /^Shake the jar: 2 folded slips/ });
    await jar.scrollIntoViewIfNeeded();
    const glass = (await jar.boundingBox())!;
    await page.mouse.move(glass.x + glass.width / 2, glass.y + glass.height / 2);
    await page.mouse.down();
    await page.mouse.move(glass.x + glass.width / 2 - 60, glass.y + glass.height / 2, { steps: 5 });
    await expect(jar).toHaveClass(/is-held/);
    await page.mouse.up();
    await expect(jar).not.toHaveClass(/is-held/);
    await jar.click({ force: true });

    // The music box is off until it is turned on, and stops when it is turned off.
    const music = page.getByRole("button", { name: /^Music/ });
    await expect(music).toHaveAttribute("aria-pressed", "false");
    await music.click();
    await expect(music).toHaveAttribute("aria-pressed", "true");
    await jar.click({ force: true });
    await music.click();
    await expect(music).toHaveAttribute("aria-pressed", "false");
    expect(errors).toEqual([]);
  });
