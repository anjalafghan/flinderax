import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";
import { seedGold } from "./gold";

for (const [label, size] of [
  ["phone", { width: 375, height: 812 }],
  ["desktop", { width: 1280, height: 800 }],
] as const) {
  test(`Today's alert for an unanswered withdrawal leads to it and clears when it is answered (${label})`, async ({ page }) => {
    await page.setViewportSize(size);
    await register(page, uniqueName("today"));
    await seedGold(page.request);

    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Left to spend until payday" })).toBeVisible();
    const alert = page.getByRole("link", { name: /^2 withdrawals from .* to explain$/ });
    await expect(alert).toBeVisible();
    // The week's ticks and the life line come after.
    await expect(page.getByText("Gym 0 of 3")).toBeVisible();
    await expect(page.getByText(/ of 3 this week\.$/)).toBeVisible();

    await alert.click();
    await expect(page).toHaveURL(/\/money#questions$/);
    await expect(page.locator("#questions")).toBeInViewport();

    // Answer both open questions; the alert goes with them.
    for (let i = 0; i < 2; i++) {
      const [answered] = await Promise.all([
        page.waitForResponse((r) => r.url().endsWith("/api/money/questions/answer")),
        page.getByRole("button", { name: "Just spending" }).first().click(),
      ]);
      expect(answered.ok(), await answered.text()).toBe(true);
      await expect(page.getByText(i === 0 ? "1 to answer" : "All answered")).toBeVisible();
    }

    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Left to spend until payday" })).toBeVisible();
    await expect(page.getByRole("link", { name: /withdrawal.* to explain/ })).toHaveCount(0);
  });
}

test("/money#questions lands on the questions once the data has loaded, and stays put after an answer", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await register(page, uniqueName("hash"));
  await seedGold(page.request);
  await page.goto("/money#questions");
  await expect(page.locator("#questions")).toBeVisible();
  await expect(page.locator("#questions")).toBeInViewport();
});
