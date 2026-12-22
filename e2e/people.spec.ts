import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// People: add a friend to catch up with every 30 days, one tap on Caught up, and the row reads
// due in 30 days. Health: a weight and a waist typed as text appear in the charts.

test("add a person every 30 days, tap Caught up, and the row reads due in 30 days", async ({ page }) => {
  await register(page, uniqueName("people"));
  await page.goto("/people");
  await expect(page.getByRole("heading", { name: "People", level: 1 })).toBeVisible();

  await page.getByRole("button", { name: "Add a person" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Friend A");
  await page.getByLabel("Catch up every (days)").fill("30");
  await page.getByRole("button", { name: "Add person" }).click();

  const row = page.getByRole("listitem").filter({ hasText: "Friend A" });
  await expect(row).toContainText("Not caught up yet");
  await row.getByRole("button", { name: "Caught up with Friend A" }).click();
  await expect(row).toContainText("due in 30 days");
});

test("health: a weight typed as text is the figure shown", async ({ page }) => {
  await register(page, uniqueName("health"));
  await page.goto("/me/health");
  await expect(page.getByRole("heading", { name: "Health", level: 1 })).toBeVisible();
  await expect(page.getByText("Add your weight and waist to start")).toBeVisible();
  await page.getByRole("button", { name: "Add weight" }).click();
  await page.getByLabel("Weight (kg)").fill("70.5");
  await page.getByRole("form", { name: "Add weight" }).getByRole("button", { name: "Add weight" }).click();
  await expect(page.getByText(/The chart starts with your third reading/)).toBeVisible();
  await expect(page.getByRole("list", { name: "Recent weight readings" }).getByRole("listitem")).toHaveText(/70\.5 kg/);
});
