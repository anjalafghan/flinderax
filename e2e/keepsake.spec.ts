import { expect, test } from "./fixtures";
import { register, startJar, uniqueName } from "./helpers";
import { aDateWithAKeepsake } from "./made";

test("a date that never was a slip has a 3D keepsake: touch plays it, a drag turns it, a touch puts it back", async ({ page }) => {
  const name = uniqueName("made");
  await register(page, name);
  await startJar(page);
  await aDateWithAKeepsake(page, name);

  const packs: string[] = [];
  page.on("request", (r) => {
    if (r.url().includes(".pack?")) packs.push(r.url());
  });
  // On the month's page it waits to be touched: only the still has been asked for.
  await page.goto("/joy/year/2026/1");
  const it = page.getByRole("button", { name: /^A donut on a stand, from An evening walk/ });
  await it.scrollIntoViewIfNeeded();
  await expect(it).toHaveAttribute("aria-expanded", "false");
  await expect.poll(() => it.locator("img").evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(60);
  expect(packs).toEqual([]);

  await it.click();
  const pixel = () => it.locator("canvas").evaluate((c: HTMLCanvasElement) => [...c.getContext("2d")!.getImageData(0, 0, 1, 1).data]);
  await expect(it.locator(".is-live")).toHaveCount(1);
  // It ends on the first frame of the turn: black, and really drawn.
  await expect.poll(async () => { const [r, g, b, a] = await pixel(); return Math.max(r!, g!, b!) < 12 && a === 255; }).toBe(true);
  expect(packs).toHaveLength(1);

  // A drag turns it and is not a touch: it stays open.
  const box = (await it.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width * 0.2, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.6, y, { steps: 8 });
  await expect.poll(async () => (await pixel())[0]).toBeGreaterThan(20);
  // Held, it stays solid: the app fades a pressed button, and this is one for as long as a finger turns it.
  await page.waitForTimeout(400);
  expect(await it.evaluate((el) => [el.matches(":active"), getComputedStyle(el).opacity])).toEqual([true, "1"]);
  await page.waitForTimeout(120); // held still, so letting go does not send it spinning
  await page.mouse.up();
  await expect(it).toHaveAttribute("aria-expanded", "true");

  // Touched again it goes back to the still, and nothing is asked for twice.
  await it.click();
  await expect(it).toHaveAttribute("aria-expanded", "false");
  await expect(it.locator(".is-live")).toHaveCount(0);
  expect(packs).toHaveLength(1);
});
