import type { Page } from "@playwright/test";

import { expect, test } from "./fixtures";
import { IST } from "./gold";
import { register, startJar, uniqueName } from "./helpers";

const post = async (page: Page, url: string, data: unknown) => {
  const r = await page.request.post(url, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), await r.text()).toBe(true);
  return r.json();
};
const act = (page: Page, data: unknown) => post(page, "/api/week/habits", data);
const today = () => new Date().toLocaleDateString("en-CA", { timeZone: IST });

/** Nothing runs off the side, and every control in the page is tall enough for a thumb. */
async function fits(page: Page, width: number) {
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  const small = await page.locator("main section, main article").filter({ hasText: /My habits|Add habit/ }).first()
    .locator("button:visible, summary:visible, a:visible, label:has(input):visible")
    .evaluateAll((els) => els.filter((e) => Math.round(e.getBoundingClientRect().height) < 44).map((e) => e.textContent));
  expect(small, "controls under 44px").toEqual([]);
}

for (const width of [375, 1280]) {
  test(`Me and Today share the same check-in at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await register(page, uniqueName("habit"));
    await page.goto("/me");
    await page.getByRole("button", { name: "Add habit" }).click();
    await page.getByLabel("Habit name").fill("Read on the train");
    await page.getByRole("button", { name: "Save habit" }).click();
    await expect(page.getByRole("heading", { name: "Read on the train" })).toBeVisible();
    await fits(page, width);

    await page.goto("/");
    const check = page.getByRole("button", { name: "Read on the train today" });
    await check.click();
    await expect(check).toHaveAttribute("aria-pressed", "true");
    await fits(page, width);
    await page.getByRole("link", { name: "View habits" }).click();
    const day = page.locator('button[aria-current="date"][aria-label^="Read on the train on "]');
    await expect(day).toHaveAttribute("aria-pressed", "true");
    await day.focus();
    await page.keyboard.press("Space");
    await expect(day).toHaveAttribute("aria-pressed", "false");
    await expect(day, "the keyboard keeps its place").toBeFocused();
    await page.goto("/");
    await expect(check).toHaveAttribute("aria-pressed", "false");
  });

  test(`a habit is planned, rested and undone with the keyboard alone at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await register(page, uniqueName("habitkeys"));
    await page.goto("/me");
    const press = async (l: ReturnType<Page["getByRole"]>, key = "Enter") => {
      await l.focus();
      await page.keyboard.press(key);
    };
    await press(page.getByRole("button", { name: "Add habit" }));
    await page.getByLabel("Habit name").focus();
    await page.keyboard.type("Stretch");
    await press(page.getByText("Preferred days & short version"));
    const days = page.getByRole("group", { name: /^Preferred days/ }).getByRole("button");
    for (let i = 0; i < 7; i++) await press(days.nth(i), "Space");
    // A blank length in a folded section must not swallow the save without a word.
    await page.getByLabel("Minutes").fill("");
    await press(page.getByText("Preferred days & short version"));
    await press(page.getByRole("button", { name: "Save habit" }));
    await expect(page.getByLabel("Minutes")).toBeVisible();
    await page.getByLabel("Minutes").fill("20");
    await page.getByLabel("Short version", { exact: true }).fill("Touch your toes");
    await press(page.getByRole("button", { name: "Save habit" }));
    await expect(page.getByText("20:00 · 20 min")).toBeVisible();
    await fits(page, width);

    await page.goto("/");
    await press(page.getByText("Adjust today", { exact: true }));
    await fits(page, width);
    await press(page.getByRole("button", { name: "Rest today" }));
    await expect(page.getByText("Resting today")).toBeVisible();
    await press(page.getByRole("button", { name: "Undo", exact: true }));
    await expect(page.getByRole("button", { name: "Stretch today" })).toHaveAttribute("aria-pressed", "false");
  });
}

test("a confirmed date counts for time together and can count for a habit too, for its owner only", async ({ page, partner }) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await register(page, uniqueName("habitus"));
  await startJar(page);
  const { code } = await post(page, "/api/couple/invite", {});
  await register(partner, uniqueName("habitother"));
  await post(partner, "/api/couple/join", { code });
  const kept = await post(page, "/api/dates/history/custom", { title: "Lake walk", on: today(), place: "", note: "", setting: "" });
  await post(page, `/api/dates/history/${kept.to.split("#k").pop()}/happened`, { happened: "1" });
  await act(page, { action: "create", name: "Walk", target: 2, from_dates: false });

  await page.goto("/joy/kept");
  await page.getByRole("link", { name: "My habits" }).click();
  await expect(page.getByText(/Choose Add habit, then Count confirmed dates/)).toBeVisible();
  await page.getByRole("button", { name: "Add habit" }).click();
  await page.getByLabel("Count confirmed dates from Us").check();
  await page.getByRole("button", { name: "Save habit" }).click();
  await expect(page.getByText("1 of 1 day · Goal met")).toBeVisible();
  await page.getByRole("button", { name: "Walk", exact: true }).click();
  await expect(page.getByRole("button", { name: "✓ Walk" })).toHaveAttribute("aria-pressed", "true");
  await fits(page, 375);
  await page.goto("/");
  await expect(page.getByRole("link", { name: "From Us ✓" })).toBeVisible();
  await fits(page, 375);

  const theirs = await (await partner.request.get("/api/week/habits")).json();
  expect(theirs.habits).toEqual([]);
});
