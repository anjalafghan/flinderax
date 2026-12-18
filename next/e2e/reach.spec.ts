import type { Locator, Page } from "@playwright/test";

import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// Reach: every user-facing feature is reached from Today by taps only, at phone width (375 px), and
// its controls are at least 44 px tall. Data the test needs (a wallet, a payment it pays) is made
// through the API; getting to each feature is taps. Synthetic names, round amounts.

test.use({ viewport: { width: 375, height: 800 } });

/** At least 44 px tall: a thumb can hit it. */
async function tall(l: Locator) {
  const box = await l.boundingBox();
  expect(box, "on screen").not.toBeNull();
  expect(box!.height, (await l.getAttribute("aria-label")) ?? (await l.textContent()) ?? "control").toBeGreaterThanOrEqual(44);
}

/** From Today, by taps: the Money place, then one of its pages. */
async function money(page: Page, tab: string) {
  await page.getByRole("link", { name: "joy, today" }).click();
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Money", exact: true }).click();
  await page.getByRole("navigation", { name: "Money pages" }).getByRole("link", { name: tab, exact: true }).click();
}

const post = async (page: Page, url: string, data: unknown) => {
  const r = await page.request.post(url, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), await r.text()).toBe(true);
  return r.json();
};

test("batch A: spending's breakdown, search and filters, sort by payee, fixing a hand-typed payment, remember for this payee", async ({ page }) => {
  await register(page, uniqueName("reacha"));
  await post(page, "/api/account/create", { name: "Wallet", kind: "cash", balance: "1,000" });
  await page.goto("/");

  await money(page, "Spending");
  await expect(page).toHaveURL(/\/money\/transactions$/);
  // The breakdown, summed by the server.
  await expect(page.getByRole("region", { name: "This pay period" })).toBeVisible();
  // Add a hand-typed payment, then fix it.
  await page.getByRole("button", { name: "Add a transaction" }).click();
  const add = page.getByRole("form", { name: "Add a transaction" });
  await add.getByLabel("Amount (₹)").fill("120");
  await add.getByLabel("Payee").fill("Tea stall");
  await add.getByLabel("Category").selectOption("food");
  await add.getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Added." })).toBeVisible();

  const list = page.getByRole("list", { name: "Transactions" });
  const tea = list.getByRole("listitem", { name: "Tea stall" });
  // Remember for this payee.
  const remember = tea.getByRole("checkbox", { name: "Remember for this payee" });
  await expect(remember).toBeVisible();
  await tall(tea.locator("label", { hasText: "Remember for this payee" }));
  // Fix it.
  const edit = tea.getByRole("button", { name: "Edit" });
  await tall(edit);
  await edit.click();
  const fix = tea.getByRole("form", { name: "Fix Tea stall" });
  await fix.getByLabel("Amount (₹)").fill("150");
  await fix.getByRole("button", { name: "Save" }).click();
  await expect(tea.getByText("−₹150")).toBeVisible();

  // Search and filters.
  const search = page.getByRole("searchbox", { name: "Search payee or amount" });
  await tall(search);
  await tall(page.getByRole("combobox", { name: "Account or card" }));
  await tall(page.getByRole("combobox", { name: "Category", exact: true }));
  await search.fill("nothing like it");
  await expect(page.getByText("Nothing matches.")).toBeVisible();
  await search.fill("tea");
  await expect(tea).toBeVisible();

  // Sort by payee, and re-file imported rows.
  const sort = page.getByRole("link", { name: "Sort by payee" });
  await tall(sort);
  await sort.click();
  await expect(page.getByRole("heading", { name: "Sort by payee", level: 1 })).toBeVisible();
  const refile = page.getByRole("button", { name: "Re-file imported rows" });
  await tall(refile);
  await refile.click();
  await expect(page.getByText("No imported rows changed.")).toBeVisible();
});

test("batch A: add a card, its settings, a charge not posted yet, and delete it (refused while it pays a payment)", async ({ page }) => {
  await register(page, uniqueName("reachc"));
  await page.goto("/");

  await money(page, "Cards");
  const addCard = page.getByRole("button", { name: "Add a card" });
  await tall(addCard);
  await addCard.click();
  const form = page.getByRole("form", { name: "Add a card" });
  await form.getByLabel("Name").fill("Reach Card");
  await form.getByLabel("Statement day").fill("5");
  await form.getByLabel("Due day").fill("25");
  await form.getByLabel("Credit limit (₹)").fill("1,00,000");
  await form.getByRole("button", { name: "Add card" }).click();
  const row = page.getByRole("listitem").filter({ hasText: "Reach Card" });
  await expect(row).toBeVisible();
  await row.getByRole("link", { name: /Reach Card/ }).click();
  await expect(page.getByRole("heading", { name: "Reach Card", level: 1 })).toBeVisible();

  // Card settings: the limit typed in rupees, read by the server.
  const editCard = page.getByRole("button", { name: "Edit card" });
  await tall(editCard);
  await editCard.click();
  const settings = page.getByRole("form", { name: "Edit Reach Card" });
  await expect(settings.getByLabel("Credit limit (₹)")).toHaveValue("100000");
  await settings.getByLabel("Credit limit (₹)").fill("2,00,000");
  await settings.getByRole("button", { name: "Save" }).click();
  await expect(settings).toHaveCount(0);

  // A charge not posted yet.
  const addCharge = page.getByRole("button", { name: "Add a charge" });
  await tall(addCharge);
  await addCharge.click();
  const charge = page.getByRole("form", { name: "Add a charge not posted yet" });
  await charge.getByLabel("What for").fill("Petrol");
  await charge.getByLabel("Amount (₹)").fill("500");
  await charge.getByRole("button", { name: "Add charge" }).click();
  const petrol = page.getByRole("listitem").filter({ hasText: "Petrol" });
  await expect(petrol).toBeVisible();
  const clear = petrol.getByRole("button", { name: "Clear Petrol" });
  await tall(clear);
  await clear.click();
  await expect(petrol).toHaveCount(0);

  // A payment it pays keeps it: the server refuses and says what to do.
  const cardId = page.url().split("/").pop()!;
  await post(page, "/api/plan/commitment/create", { label: "Streaming", amount_paise: 64_900, day_of_month: 10, category: "subscriptions", frequency: "monthly", card_id: cardId });
  const del = page.getByRole("button", { name: "Delete card" });
  await tall(del);
  await del.click();
  await page.getByRole("button", { name: /Delete this card\?/ }).click();
  await expect(page.getByRole("alert").filter({ hasText: "Streaming is paid by this card" })).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/money/cards/${cardId}$`));
});
