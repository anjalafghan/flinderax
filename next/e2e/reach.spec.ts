import type { Locator, Page } from "@playwright/test";

import { expect, test } from "./fixtures";
import { seedGold } from "./gold";
import { register, uniqueName } from "./helpers";

// Every feature a person can use has a control they can reach by tapping, starting from Today:
// the main menu, then the place's tab, then any link or "More" on the page. No URL is typed after
// sign-up. A feature that only shows when there is something to act on gets that something from the
// seed (a card, two accounts, goals and a want). Checked on a phone, where menus are tightest.

const PHONE = { width: 375, height: 812 };

type Step = { link: string | RegExp } | { button: string | RegExp };
type Feature = [what: string, place: "Today" | "Money" | "Us" | "Me", tab: string | null, steps: Step[], control: (p: Page) => Locator];

const btn = (name: string | RegExp) => (p: Page) => p.getByRole("main").getByRole("button", { name, exact: typeof name === "string" }).first();
const form = (name: string) => (p: Page) => p.getByRole("form", { name });
const link = (name: string | RegExp) => (p: Page) => p.getByRole("main").getByRole("link", { name, exact: typeof name === "string" }).first();

const FEATURES: Feature[] = [
  // Money
  ["read a bank text", "Money", "Overview", [], btn("Read")],
  ["add a transaction", "Money", "Spending", [], btn("Add a transaction")],
  ["add a card", "Money", "Cards", [], btn("Add a card")],
  ["edit a card", "Money", "Cards", [{ link: /Example Card/ }], btn("Edit card")],
  ["delete a card", "Money", "Cards", [{ link: /Example Card/ }], btn("Delete card")],
  ["add a card EMI", "Money", "Cards", [{ link: /Example Card/ }], btn("Add an EMI")],
  ["add a card charge not yet posted", "Money", "Cards", [{ link: /Example Card/ }], btn("Add a charge")],
  ["record what the card app says", "Money", "Cards", [{ link: /Example Card/ }], btn("Record")],
  ["add an account", "Money", "Accounts", [{ link: "Add an account" }], form("Add account")],
  ["edit an account", "Money", "Accounts", [], btn("Edit HDFC")],
  ["set an account's balance", "Money", "Accounts", [], btn("Set HDFC balance")],
  ["ask whether you can afford something", "Money", "Budget", [], btn("Can I afford…?")],
  ["pause a want", "Money", "Budget", [{ button: "More for Want A" }], btn("Pause Want A")],
  ["take money back from a want", "Money", "Budget", [{ button: "More for Want A" }], btn("Take back from Want A")],
  ["mark a want bought", "Money", "Budget", [{ button: "More for Want A" }], btn("Bought Want A")],
  ["set a want's monthly amount", "Money", "Budget", [{ button: "More for Want A" }], btn("Save Want A a month")],
  ["add a fixed payment", "Money", "Budget", [{ link: "Fixed payments" }], btn("Add a fixed payment")],
  ["edit a fixed payment", "Money", "Budget", [{ link: "Fixed payments" }], btn("Edit")],
  ["delete a fixed payment", "Money", "Budget", [{ link: "Fixed payments" }], btn("Delete")],
  ["add a goal", "Money", "Budget", [{ link: "Goals" }], btn("Add a goal")],
  ["edit a goal", "Money", "Budget", [{ link: "Goals" }], btn("Edit Emergency")],
  ["put money in a goal", "Money", "Budget", [{ link: "Goals" }], btn("Put money in Emergency")],
  ["archive a goal", "Money", "Budget", [{ link: "Goals" }], btn("Archive Emergency")],
  ["add income", "Money", "Budget", [{ link: "Pay and settings" }], btn("Add income")],
  ["edit income", "Money", "Budget", [{ link: "Pay and settings" }], btn("Edit Salary")],
  ["remove income", "Money", "Budget", [{ link: "Pay and settings" }], btn("Remove Salary")],
  ["change the money settings", "Money", "Budget", [{ link: "Pay and settings" }], btn("Save settings")],
  ["find accounts from Pay and settings", "Money", "Budget", [{ link: "Pay and settings" }], link("Money › Accounts")],
  // Me
  ["tick a gym day", "Me", "This week", [], btn("Gym on Monday")],
  ["set the week's targets", "Me", "This week", [], btn("Save targets")],
  ["start the treat jar", "Me", "Treats", [], btn("Start the treat jar")],
  ["add a weight", "Me", "Health", [], btn("Add weight")],
  ["add a waist", "Me", "Health", [], btn("Add waist")],
  ["add a check-up", "Me", "Health", [], btn("Add check-up")],
  ["download my data", "Me", "Settings", [], btn("Download my data")],
  ["make a token", "Me", "Settings", [], btn("Make a token")],
  ["get the calendar link", "Me", "Settings", [], btn("Copy the calendar link")],
  ["make a new calendar link", "Me", "Settings", [], btn("Make a new calendar link")],
  ["sign out", "Me", "Settings", [], btn("Sign out")],
  // Us
  ["add a person", "Us", "People", [], btn("Add person")],
];

async function from_today(page: Page, place: Feature[1], tab: string | null, steps: Step[]) {
  await page.getByRole("link", { name: "joy, today" }).first().click();
  await expect(page).toHaveURL(/\/$/);
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: place, exact: true }).click();
  if (tab) await page.getByRole("navigation", { name: `${place} pages` }).getByRole("link", { name: tab, exact: true }).click();
  for (const s of steps) {
    const main = page.getByRole("main");
    if ("link" in s) await main.getByRole("link", { name: s.link, exact: typeof s.link === "string" }).first().click();
    else await main.getByRole("button", { name: s.button, exact: typeof s.button === "string" }).first().click();
  }
}

test.describe("every feature is reachable by tapping from Today", () => {
  test.use({ viewport: PHONE });

  test("money, me and people", async ({ page }) => {
    test.setTimeout(120_000);
    await register(page, uniqueName("reach"));
    await seedGold(page.request);
    const card = await page.request.post("/api/card/create", {
      data: { card_name: "Example Card", card_bank: "Example Bank", card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255], last_4_digits: "4242", credit_limit_paise: 10_000_000 },
      headers: { "X-Joy": "1" },
    });
    expect(card.ok()).toBe(true);
    await page.goto("/");

    const missing: string[] = [];
    for (const [what, place, tab, steps, control] of FEATURES) {
      try {
        await from_today(page, place, tab, steps);
        await expect(control(page)).toBeVisible({ timeout: 5_000 });
      } catch {
        missing.push(`${what} (${place} › ${tab ?? ""}${steps.length ? " › …" : ""})`);
      }
    }
    expect(missing, "features with no control reachable from Today").toEqual([]);
  });

  test("a person's page: dates, catch-ups, archive", async ({ page }) => {
    await register(page, uniqueName("reachp"));
    await from_today(page, "Us", "People", []);
    await page.getByLabel("Name").fill("Person A");
    await page.getByRole("button", { name: "Add person" }).click();
    await from_today(page, "Us", "People", [{ link: /Person A/ }]);
    await expect(page.getByRole("form", { name: "Add a date" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Caught up" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Archive" })).toBeVisible();
  });
});
