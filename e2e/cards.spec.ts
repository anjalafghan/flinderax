import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// Cards: a card made through the API (adding one has no screen yet, D20), its figures recorded from
// the page as typed rupees (the server reads them, F-I5), the history, and the server's refusal to
// delete the figure the card's spending is counted from.

test("record a card's figures, see them owed and in the history; the base can't be deleted", async ({ page }) => {
  await register(page, uniqueName("cards"));
  const r = await page.request.post("/api/card/create", {
    data: { card_name: "Example Card", card_bank: "Example Bank", card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255], last_4_digits: "4242", credit_limit_paise: 10_000_000 },
    headers: { "X-Joy": "1" },
  });
  expect(r.ok(), await r.text()).toBe(true);

  await page.goto("/money/cards");
  await expect(page.getByRole("heading", { name: "Cards", level: 1 })).toBeVisible();
  const row = page.getByRole("listitem").filter({ hasText: "Example Card" });
  await expect(row).toContainText("Owed ₹0");

  await row.getByRole("link", { name: /Example Card/ }).click();
  await expect(page.getByRole("heading", { name: "Example Card", level: 1 })).toBeVisible();
  // A card with no figure yet: what it owed before joy tracked it, by default.
  const figures = page.getByRole("button", { name: "Type in figures" });
  const sheet = page.getByRole("dialog");
  const saved = page.getByRole("status").filter({ hasText: "Saved" }).first();
  await figures.click();
  await expect(page.getByLabel("This is what I owed before joy tracked the card")).toBeChecked();
  await page.getByLabel("Statement due").fill("5,000");
  await page.getByLabel("Outstanding").fill("7,500");
  await page.getByRole("button", { name: "Record" }).click();
  await expect(sheet).toHaveCount(0);
  await expect(saved).toBeVisible();

  await page.getByRole("main").getByRole("link", { name: "Cards" }).click();
  await expect(row).toContainText("Owed ₹7,500.00");
  await expect(row).toContainText("8% of ₹1,00,000.00 limit used");
  await expect(page.getByText("₹7,500.00 due across your cards")).toBeVisible();

  await row.getByRole("link", { name: /Example Card/ }).click();
  await figures.click();
  await expect(sheet.getByRole("button", { name: "Record" })).toBeVisible();
  await expect(page.getByLabel("This is what I owed before joy tracked the card")).toHaveCount(0);
  await page.getByLabel("Statement due").fill("5,000");
  await page.getByLabel("Outstanding").fill("8,000");
  await page.getByRole("button", { name: "Record" }).click();
  await expect(sheet).toHaveCount(0);

  const history = page.getByRole("region", { name: "History" }).getByRole("listitem");
  await expect(history).toHaveCount(2);
  await expect(history.nth(0)).toContainText("₹8,000.00");
  await expect(history.nth(1)).toContainText("₹7,500.00");

  // The first figure is the card's starting one: the server refuses, and says why.
  await page.getByRole("button", { name: "Tidy up" }).click();
  await history.nth(1).getByRole("button", { name: "Delete" }).click();
  await history.nth(1).getByRole("button", { name: "Delete this figure?" }).click();
  await expect(page.getByRole("region", { name: "History" }).getByRole("alert")).toHaveText(
    "This is the balance the card's spending is counted from, so it can't be deleted",
  );
  await expect(history).toHaveCount(2);

  // A figure typed so the server can't read it comes back as its message.
  await figures.click();
  await page.getByLabel("Statement due").fill("5,000.123");
  await page.getByLabel("Outstanding").fill("8,000");
  await page.getByRole("button", { name: "Record" }).click();
  await expect(sheet.getByRole("alert")).toHaveText("Statement due: That amount didn't look right.");
  await expect(history).toHaveCount(2);

  await page.goto("/money");
  await expect(page.getByRole("heading", { name: "Safe to spend" })).toBeVisible();
});
