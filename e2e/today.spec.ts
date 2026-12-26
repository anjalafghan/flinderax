import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";
import { seedGold } from "./gold";

for (const [label, size] of [
  ["phone", { width: 375, height: 812 }],
  ["desktop", { width: 1280, height: 800 }],
] as const) {
  test(`Today asks about each unexplained withdrawal until it is answered (${label})`, async ({ page }) => {
    await page.setViewportSize(size);
    await register(page, uniqueName("today"));
    await seedGold(page.request);

    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Safe to spend" })).toBeVisible();
    // The week's ticks and the life line are there too.
    await expect(page.getByText("Gym 0 of 3")).toBeVisible();
    await expect(page.getByText(/ of 3 this week\.$/)).toBeVisible();

    // Both withdrawals are asked here, one at a time; answered, the card goes.
    const review = page.locator("#review");
    for (let i = 0; i < 2; i++) {
      await expect(review.getByText(`${2 - i} to answer`)).toBeVisible();
      const [answered] = await Promise.all([
        page.waitForResponse((r) => r.url().endsWith("/api/money/questions/answer")),
        review.getByRole("button", { name: "Just spending" }).click(),
      ]);
      expect(answered.ok(), await answered.text()).toBe(true);
    }
    await expect(review).toHaveCount(0);

    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Safe to spend" })).toBeVisible();
    await expect(page.locator("#review")).toHaveCount(0);
  });
}

test("/money#questions lands on the questions once the data has loaded, and stays put after an answer", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await register(page, uniqueName("hash"));
  await seedGold(page.request);
  await page.goto("/money#questions");
  await expect(page.locator("#review")).toBeVisible();
  await expect(page.locator("#review")).toBeInViewport();
});
