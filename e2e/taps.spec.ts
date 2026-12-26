import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { register, startJar, uniqueName } from "./helpers";
import { post, seedGold } from "./gold";
import { LIMIT, tapper } from "./taps";

const plus = (p: Page) => p.getByRole("button", { name: "Add or update" });
const dialog = (p: Page) => p.getByRole("dialog");
test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await register(page, uniqueName("taps"));
});

async function draft(page: Page) {
  await startJar(page);
  await page.goto("/money");
  const taps = tapper(page);
  await taps.tap(plus(page));
  await taps.tap(dialog(page).getByRole("button", { name: "Slip", exact: true }));
  await dialog(page).getByLabel("The idea").fill("Kite flying");
  await dialog(page).getByLabel("Cost for both of us").fill("200");
  return { taps, save: dialog(page).getByRole("button", { name: "Save", exact: true }) };
}

test("a slip is saved in 3 taps from Money", async ({ page }) => {
  const { taps, save } = await draft(page);
  await taps.tap(save);
  await expect(dialog(page)).toHaveCount(0);
  expect(taps.count()).toBe(LIMIT);
  await expect(page).toHaveURL(/\/money$/);
  await page.goto("/joy/slips");
  await expect(page.getByText("Kite flying", { exact: true }).first()).toBeVisible();
});

test("two Save events create one slip", async ({ page }) => {
  const { save } = await draft(page);
  let posts = 0;
  page.on("request", r => { if (r.method() === "POST" && r.url().endsWith("/api/dates/slips")) posts++; });
  await save.evaluate((el: HTMLButtonElement) => { el.click(); el.click(); });
  await expect(dialog(page)).toHaveCount(0);
  expect(posts).toBe(1);
});

test("offline saves wait in the outbox", async ({ page }) => {
  const { save } = await draft(page);
  await page.context().setOffline(true);
  await save.click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByText(/No signal: saved on this phone/).first()).toBeVisible();
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("joy-outbox-v1") ?? "[]").length)).toBe(1);
});

test("phone Back protects drafts and Add more carries them to the full form", async ({ page }) => {
  await draft(page);
  await page.goBack();
  await dialog(page).getByText("Keep writing").click();
  await dialog(page).getByText("Add more").click();
  await expect(page.locator("#f-title")).toHaveValue("Kite flying");
  await expect(page.locator("#f-cost")).toHaveValue("200");
});

for (const kind of ["bank", "typed", "fixed"]) test(kind + " payment saves in three taps", async ({ page }) => {
  const day = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Kolkata" });
  const [y, m, d] = day.split("-");
  if (kind === "typed") {
    const { account_id } = await post(page.request, "/api/account/create", { name: "Wallet", kind: "cash", balance: "1000" });
    await post(page.request, "/api/ingest/transactions/create", { account_id, occurred_on: day, direction: "debit", amount: "120", merchant: "Tea stall", category: "food" });
  } else {
    await seedGold(page.request);
    if (kind === "bank") await post(page.request, "/api/ingest/parse", { text: `Sent Rs.40.00 From HDFC Bank A/C *1111 To TEA CORNER On ${d}/${m}/${y!.slice(2)} Ref 612345670001 Not You?` });
  }
  await page.goto("/");
  const taps = tapper(page);
  await taps.tap(plus(page));
  const name = kind === "fixed" ? /^Rent/ : kind === "typed" ? /Tea stall/i : /Tea corner/i;
  await taps.tap(dialog(page).getByRole("button", { name }).first());
  if (kind !== "bank") await dialog(page).getByLabel("Amount (₹)").fill("150");
  const result = page.waitForResponse(r => r.url().endsWith(kind === "fixed" ? "/commitment/update" : "/transactions/update"));
  await taps.tap(dialog(page).getByRole("button", { name: kind === "bank" ? /^Eating out\??$/ : /^Save$/ }));
  const response = await result;
  expect(response.ok()).toBe(true);
  const body = response.request().postDataJSON();
  if (kind === "bank") expect(body.category).toBe("food");
  else if (kind === "typed") expect(body.amount).toBe("150");
  else expect(body.amount ?? body.amount_paise).toEqual(body.amount ? "150" : 15000);
  await expect(dialog(page)).toHaveCount(0);
  expect(taps.count()).toBeLessThanOrEqual(LIMIT);
});
