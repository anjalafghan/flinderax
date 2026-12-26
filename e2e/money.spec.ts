import { expect, test } from "./fixtures";
import { register, reviewUntil, uniqueName } from "./helpers";
import { seedGold } from "./gold";

test("Kotak's gap, explained, answered and gone; a typed balance is checked", async ({ page }) => {
  await register(page, uniqueName("money"));
  const { kotak, gold } = await seedGold(page.request);

  await page.goto("/money/accounts");
  const account = page.locator(`#account-${kotak}`);
  await expect(account.getByText("₹6,839 short")).toBeVisible();
  await expect(account.getByText(`₹31,870 on ${gold.short} took ₹6,839 of goal money`)).toBeVisible();
  await page.goto("/money/budget");
  const backup = page.getByRole("list", { name: "Goals", exact: true }).getByRole("listitem").filter({ hasText: "Backup" });
  await expect(backup).toBeVisible();
  await expect(backup.getByText(/left to refill, estimated by/)).toHaveCount(0);

  // Today says so too and links to Goals, where the ways to close it are.
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Safe to spend" })).toBeVisible();
  await page.getByRole("link", { name: /₹6,839 promised to .* isn't in the bank yet/ }).click();
  await expect(page).toHaveURL(/\/money\/budget#goals$/);
  // The old /money#account-... link lands on Accounts.
  await page.goto(`/money#account-${kotak}`);
  await expect(page).toHaveURL(new RegExp(`/money/accounts#account-${kotak}$`));

  // Answer the ₹31,870 as Invested: it took goal money, the gap goes, a goal is drawn on.
  await page.goto("/money");
  const question = page.locator("article").filter({ hasText: new RegExp(`₹31,870 to .* on ${gold.short}\\. What was it\\?`) });
  await reviewUntil(page, question);
  await question.getByRole("button", { name: "Saved or invested" }).click();
  await question.getByRole("combobox", { name: "How it was saved" }).selectOption("invested");
  const [answered] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/money/questions/answer")),
    question.getByRole("button", { name: "Save", exact: true }).click(),
  ]);
  expect(answered.ok(), await answered.text()).toBe(true);
  await page.goto("/money/budget");
  // Backup, the lowest priority, gave its money first: it says when it is whole again.
  await expect(backup.getByText(/left to refill, estimated by/)).toBeVisible();
  await expect(backup).toContainText("₹0 of ₹1,00,000");
  const emergency = page.getByRole("list", { name: "Goals", exact: true }).getByRole("listitem").filter({ hasText: "Emergency" });
  await expect(emergency).toContainText("₹19,506 of ₹30,000");
  await page.goto("/money/accounts");
  await expect(account.getByText("₹6,839 short")).toHaveCount(0);

  // The bank app says ₹100 more than joy knew: typed in, the difference is shown.
  await account.getByRole("button", { name: "Set Kotak balance" }).click();
  await account.getByRole("textbox", { name: "Kotak balance" }).fill("20,564");
  await account.getByRole("button", { name: "Save" }).click();
  await expect(account.getByText("Kotak says ₹20,564; joy expected ₹20,464")).toBeVisible();
});
