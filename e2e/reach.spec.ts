import type { Locator, Page } from "@playwright/test";

import { expect, test } from "./fixtures";
import { seedGold } from "./gold";
import { PASSWORD, register, reviewUntil, startJar, uniqueName } from "./helpers";
import { aDateWithAKeepsake } from "./made";

// Every feature a person can use has a control they can reach by tapping, starting from Today:
// the main menu, then the place's tab, then any link or "More" on the page. No URL is typed after
// sign-up. A feature that only shows when there is something to act on gets that something from the
// seed (a card, two accounts, goals and a want). Checked on a phone, where menus are tightest, and
// the batch A walk-throughs also check that their controls are at least 44 px tall.

const PHONE = { width: 375, height: 812 };

type Step = { link: string | RegExp } | { button: string | RegExp };
type Feature = [what: string, place: "Today" | "Money" | "Us" | "Me", tab: string | null, steps: Step[], control: (p: Page) => Locator];

const btn = (name: string | RegExp) => (p: Page) => p.getByRole("main").getByRole("button", { name, exact: typeof name === "string" }).first();
const form = (name: string) => (p: Page) => p.getByRole("form", { name });
const link = (name: string | RegExp) => (p: Page) => p.getByRole("main").getByRole("link", { name, exact: typeof name === "string" }).first();

// Adding a transaction (and fixing one), the spending breakdown, search and filters, Sort by payee,
// and adding, editing and deleting a card and its charges not posted yet are walked through in full
// by the batch A tests below, so they have no row here.
const FEATURES: Feature[] = [
  // Today's boxes (office travel, donation and travel only show once there is such a payment or spend)
  ["see the Goals box", "Today", null, [], btn(/^Goals:/)],
  ["see the Savings box", "Today", null, [], btn(/^Savings:/)],
  ["see where the money is", "Today", null, [], (p) => p.getByRole("main").getByRole("list", { name: "What it is kept for" })],
  ["answer what waits, one at a time", "Today", null, [], btn("Later, show the next one")],
  // Money
  ["read a bank text", "Money", "Overview", [], btn("Read")],
  ["say what money that came in was", "Money", "Overview", [], btn("Save it")],
  ["see and change the payees joy remembers", "Money", "Spending", [{ link: "Sort by payee" }], (p) => p.getByRole("main").getByRole("region", { name: "Payees joy remembers" })],
  ["file several payments together", "Money", "Spending", [{ button: "Choose several" }], btn("File")],
  ["see bills on a month calendar", "Money", "Budget", [{ button: "Month" }], (p) => p.getByRole("group", { name: /^Bills in / })],
  ["add a card EMI", "Money", "Cards", [{ link: /Example Card/ }], btn("Add an EMI")],
  ["record what the card app says", "Money", "Cards", [{ link: /Example Card/ }], btn(/^(Record|Type them in)$/)],
  ["add an account", "Money", "Accounts", [{ link: "Add an account" }], form("Add account")],
  ["edit an account", "Money", "Accounts", [{ button: "Edit an account" }], btn("Edit HDFC")],
  ["set an account's balance", "Money", "Accounts", [], btn("Set HDFC balance")],
  ["review household finances", "Money", "Budget", [{ link: "Financial review" }], btn("Edit assumptions")],
  ["ask whether you can afford something", "Money", "Budget", [], btn("Can I afford…?")],
  ["pause a want", "Money", "Budget", [{ button: "More for Want A" }], btn("Pause Want A")],
  ["take money back from a want", "Money", "Budget", [{ button: "More for Want A" }], btn("Take back from Want A")],
  ["mark a want bought", "Money", "Budget", [{ button: "More for Want A" }], btn("Bought Want A")],
  ["set a want's monthly amount", "Money", "Budget", [{ button: "More for Want A" }], btn("Save Want A a month")],
  ["add a fixed payment", "Money", "Budget", [{ link: "Fixed payments" }], btn("Add a fixed payment")],
  ["edit a fixed payment", "Money", "Budget", [{ link: "Fixed payments" }, { button: /^Change / }], btn("Edit")],
  ["delete a fixed payment", "Money", "Budget", [{ link: "Fixed payments" }, { button: /^Change / }], btn("Delete")],
  ["add a goal", "Money", "Budget", [{ link: "Goals" }], btn("Add a goal")],
  ["edit a goal", "Money", "Budget", [{ link: "Goals" }, { button: "More for Emergency" }], btn("Edit Emergency")],
  ["put money in a goal", "Money", "Budget", [{ link: "Goals" }], btn("Put money in Emergency")],
  ["archive a goal", "Money", "Budget", [{ link: "Goals" }, { button: "More for Emergency" }], btn("Archive Emergency")],
  // The seed's Kotak is ₹6,839 short: what of it is funded and the ways it closes (ruling 2026-12-21-funded-money).
  ["see what of savings is funded and how a gap closes", "Money", "Budget", [{ link: "Goals" }, { button: "Ways to close it" }], (p) => p.getByRole("main").getByRole("list", { name: "Ways to close Kotak's gap" })],
  ["add income", "Money", "Budget", [{ link: "Pay and settings" }], btn("Add income")],
  ["edit income", "Money", "Budget", [{ link: "Pay and settings" }], btn("Edit Salary")],
  ["remove income", "Money", "Budget", [{ link: "Pay and settings" }], btn("Remove Salary")],
  ["change a money setting", "Money", "Budget", [{ link: "Pay and settings" }, { button: /^Months start on the 1st/ }], btn("Save")],
  ["find accounts from Pay and settings", "Money", "Budget", [{ link: "Pay and settings" }], link("Money › Accounts")],
  // Me
  ["tick a gym day", "Me", "This week", [], btn("Gym on Monday")],
  ["see the year of gym days", "Me", "This week", [], (p) => p.getByRole("region", { name: "The year" })],
  ["set the week's targets", "Me", "This week", [], btn("Change targets")],
  ["start the treat jar", "Me", "Treats", [], btn("Start the treat jar")],
  ["add a weight", "Me", "Health", [], btn("Add weight")],
  ["add a waist", "Me", "Health", [], btn("Add waist")],
  ["add a check-up", "Me", "Health", [], btn("Add check-up")],
  ["download my data", "Me", "Settings", [{ button: /^Your data/ }], btn("Download my data")],
  ["make a token", "Me", "Settings", [{ button: /^Claude connector/ }], btn("Make a token")],
  ["get the calendar link", "Me", "Settings", [{ button: /^Calendar link/ }], btn("Copy the calendar link")],
  ["make a new calendar link", "Me", "Settings", [{ button: /^Calendar link/ }], btn("Make a new calendar link")],
  ["change my password", "Me", "Settings", [{ button: /^Password and sessions/ }], btn("Change password")],
  ["sign out on every device", "Me", "Settings", [{ button: /^Password and sessions/ }], btn("Sign out on every device")],
  ["sign out", "Me", "Settings", [], btn("Sign out")],
  // Us
  ["add a person", "Us", "People", [], btn("Add a person")],
  // Last: its sheet stays open over the page.
  ["ask from Today whether you can afford something", "Today", null, [{ button: "Can I afford…?" }], (p) => p.getByRole("dialog", { name: "Can I afford…?" })],
];

async function from_today(page: Page, place: Feature[1], tab: string | null, steps: Step[]) {
  await page.getByRole("link", { name: "joy, today" }).first().click();
  await expect(page).toHaveURL(/\/$/);
  if (place === "Today") {
    const details = page.getByRole("button", { name: /Pots and payments/ });
    if (await details.getAttribute("aria-expanded") === "false") await details.click();
  }
  if (place !== "Today") await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: place, exact: true }).click();
  if (tab) await page.getByRole("navigation", { name: `${place} pages` }).getByRole("link", { name: tab, exact: true }).click();
  for (const s of steps) {
    const main = page.getByRole("main");
    if ("link" in s) await main.getByRole("link", { name: s.link, exact: typeof s.link === "string" }).first().click();
    else await main.getByRole("button", { name: s.button, exact: typeof s.button === "string" }).first().click();
  }
}

/** At least 44 px tall: a thumb can hit it. */
async function tall(l: Locator) {
  const box = await l.boundingBox();
  expect(box, "on screen").not.toBeNull();
  expect(Math.round(box!.height), (await l.getAttribute("aria-label")) ?? (await l.textContent()) ?? "control").toBeGreaterThanOrEqual(44);
}

const post = async (page: Page, url: string, data: unknown) => {
  const r = await page.request.post(url, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), await r.text()).toBe(true);
  return r.json();
};

test.describe("every feature is reachable by tapping from Today", () => {
  test.use({ viewport: PHONE });

  // In parts, side by side: together they are the longest walk in the suite. Every row is in exactly one.
  const PARTS = 6;
  for (let part = 0; part < PARTS; part++) test(`money, me and people (${part + 1} of ${PARTS})`, async ({ page }) => {
    test.setTimeout(120_000);
    await register(page, uniqueName("reach"));
    await seedGold(page.request);
    const card = await page.request.post("/api/card/create", {
      data: { card_name: "Example Card", card_bank: "Example Bank", card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255], last_4_digits: "4242", credit_limit_paise: 10_000_000 },
      headers: { "X-Joy": "1" },
    });
    expect(card.ok()).toBe(true);
    // Money that came into HDFC that nothing explains asks "What was it?" (S7-T13).
    const d = new Date();
    const day = `${String(d.getDate()).padStart(2, "0")}-${d.toLocaleString("en-GB", { month: "short" }).toUpperCase()}-${String(d.getFullYear()).slice(2)}`;
    await post(page, "/api/ingest/parse", { text: `Update! INR 5,000.00 deposited in HDFC Bank A/c XX1111 on ${day} for NEFT Cr-UTIB0000052-ZERODHA BROKING LIMITED-DSCNB A/C-EXAMPLE PERSON-AXNPN35239006893.` });
    // One correction, so there is a remembered payee.
    const tea = await post(page, "/api/ingest/parse", { text: `Sent Rs.40.00 From HDFC Bank A/C *1111 To TEA CORNER On ${String(d.getDate()).padStart(2, "0")}/${String(d.getMonth() + 1).padStart(2, "0")}/${String(d.getFullYear()).slice(2)} Ref 612345670001 Not You?` });
    await post(page, "/api/ingest/transactions/update", { txn_id: tea.transaction.txn_id, category: "food" });
    await page.goto("/");

    const missing: string[] = [];
    for (const [what, place, tab, steps, control] of FEATURES.filter((_, i) => i % PARTS === part)) {
      try {
        await from_today(page, place, tab, steps);
        await expect(control(page)).toBeVisible({ timeout: 5_000 });
      } catch {
        missing.push(`${what} (${place} › ${tab ?? ""}${steps.length ? " › …" : ""})`);
      }
    }
    expect(missing, "features with no control reachable from Today").toEqual([]);
  });

  test("change my password, then sign out on every device", async ({ page }) => {
    const name = uniqueName("reachpw");
    await register(page, name);
    await from_today(page, "Me", "Settings", []);
    const NEW = "another long phrase";
    const security = page.getByRole("button", { name: /^Password and sessions/ });
    await tall(security);
    await security.click();
    await page.getByLabel("Current password").fill(PASSWORD);
    await page.getByLabel("New password").fill(NEW);
    await tall(page.getByRole("button", { name: "Change password" }));
    await page.getByRole("button", { name: "Change password" }).click();
    await expect(page.getByText("Password changed.")).toBeVisible();
    // Still signed in here.
    await page.reload();
    await security.click();
    await expect(page.getByRole("button", { name: "Sign out on every device" })).toBeVisible();
    // Sign out everywhere, with the confirm step.
    await tall(page.getByRole("button", { name: "Sign out on every device" }));
    await page.getByRole("button", { name: "Sign out on every device" }).click();
    await page.getByRole("button", { name: "Yes, sign out everywhere" }).click();
    await expect(page).toHaveURL(/\/auth/);
    // The new password signs in again; the old one does not.
    await page.locator("#username").fill(name);
    await page.locator("#password").fill(PASSWORD);
    await page.locator("form:visible button[type=submit]").click();
    await expect(page).toHaveURL(/\/auth/);
    await page.locator("#password").fill(NEW);
    await page.locator("form:visible button[type=submit]").click();
    await expect(page).not.toHaveURL(/\/auth/);
  });

  test("a date's own 3D keepsake: play it from Kept", async ({ page }) => {
    const name = uniqueName("reachk");
    await register(page, name);
    await startJar(page);
    await aDateWithAKeepsake(page, name);
    // Kept folds each date into a row; open it.
    await from_today(page, "Us", "Kept", [{ button: /An evening walk/ }]);
    const it = page.getByRole("button", { name: /^A donut on a stand, from An evening walk/ });
    await it.scrollIntoViewIfNeeded();
    await tall(it);
    // New, it plays once by itself; a touch puts it back.
    await expect(it).toHaveAttribute("aria-expanded", "true");
    await it.click();
    await expect(it).toHaveAttribute("aria-expanded", "false");
  });

  test("a person's page: dates, catch-ups, archive", async ({ page }) => {
    await register(page, uniqueName("reachp"));
    await from_today(page, "Us", "People", []);
    await page.getByRole("button", { name: "Add a person" }).click();
    await page.getByLabel("Name").fill("Person A");
    await page.getByRole("button", { name: "Add person" }).click();
    await from_today(page, "Us", "People", [{ link: /Person A/ }]);
    await expect(page.getByRole("form", { name: "Add a date" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Caught up" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Archive" })).toBeVisible();
  });

  test("batch A: spending's breakdown and its groups, search and filters, sort by payee, fixing a hand-typed payment, remember for this payee", async ({ page }) => {
    await register(page, uniqueName("reacha"));
    await post(page, "/api/account/create", { name: "Wallet", kind: "cash", balance: "1,000" });
    await page.goto("/");

    await from_today(page, "Money", "Spending", []);
    await expect(page).toHaveURL(/\/money\/transactions$/);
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
    // Remember for this payee, behind the row's category.
    const cell = tea.getByRole("button", { name: /^Category for Tea stall/ });
    await tall(cell);
    await cell.click();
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
    // The breakdown, summed by the server, on its own tab. Spending under its groups (S7-T4): a tap
    // opens the group to its tags.
    const summary = page.getByRole("button", { name: "Summary" });
    await tall(summary);
    await summary.click();
    const food = page.getByRole("region", { name: "This pay period" }).getByRole("button", { name: /^Food ₹/ });
    await tall(food);
    await food.click();
    await expect(page.getByRole("list", { name: "Food tags" }).getByRole("listitem", { name: /^Eating out ₹/ })).toBeVisible();

    // Search and filters.
    await page.getByRole("button", { name: "Payments" }).click();
    const filter = page.getByRole("button", { name: "Filter" });
    await tall(filter);
    await filter.click();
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

  test("a bill paid through CRED asks which card, comes off it in one tap, and can be taken back on the card", async ({ page }) => {
    await register(page, uniqueName("whichcard"));
    await seedGold(page.request);
    const colours = { card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255] };
    const near = await post(page, "/api/card/create", { card_name: "Near Card", card_bank: "Other Bank", last_4_digits: "4321", ...colours });
    const far = await post(page, "/api/card/create", { card_name: "Far Card", card_bank: "HDFC", last_4_digits: "8765", ...colours });
    await post(page, "/api/card/snapshot", { card_id: near.card_id, total_due: "5,000.42", outstanding: "5,000.42" });
    await post(page, "/api/card/snapshot", { card_id: far.card_id, total_due: "9,000", outstanding: "9,000" });
    // The bank's text comes after the figures were read (instants are kept to the second).
    await page.waitForTimeout(1_100);
    const [y, m, d] = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Kolkata" }).split("-");
    await post(page, "/api/ingest/parse", { text: `Sent Rs.4997.00 from Kotak Bank A/c X2222 to CRED Club on ${d}-${m}-${y!.slice(2)}. UPI Ref 635812345251.` });
    await page.goto("/");

    const ask = page.getByRole("article").filter({ hasText: "Which card was it for?" });
    await reviewUntil(page, ask);
    await tall(ask.getByRole("button", { name: "Something else" }));
    const closest = ask.getByRole("button", { name: /Near Card/ });
    await tall(closest);
    await closest.click();
    await expect(page.getByText("Taken off Near Card")).toBeVisible();

    await from_today(page, "Money", "Cards", [{ link: /Near Card/ }]);
    const paid = page.getByRole("region", { name: "Paid since the last figures" });
    await expect(paid.getByText("From Kotak")).toBeVisible();
    await expect(page.getByText("₹3.42").first()).toBeVisible();
    const undo = paid.getByRole("button", { name: "Not this card" });
    await tall(undo);
    await undo.click();
    await expect(paid).toHaveCount(0);
    await expect(page.getByText("₹5,000.42").first()).toBeVisible();
  });

  test("entered twice: a card's EMI typed again as a fixed payment is refused; a payment typed and sent by the bank is found from Today", async ({ page }) => {
    await register(page, uniqueName("twice"));
    await seedGold(page.request);
    const card = await post(page, "/api/card/create", { card_name: "Example Card", card_bank: "HDFC", card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255], last_4_digits: "7420" });
    await post(page, "/api/card/emi/create", { card_id: card.card_id, label: "AC", monthly: "3,815", remaining_principal: "11,000", months_left: 3 });
    const today = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Kolkata" });
    await post(page, "/api/ingest/transactions/create", { occurred_on: today, direction: "debit", amount: "20", merchant: "Chaiwala", category: "food", card_id: card.card_id });
    await post(page, "/api/ingest/parse", { text: `Spent Rs.20.00 On HDFC Bank Card 7420 At CHAIWALA On ${today}:00:00:02 Not You?` });
    await page.goto("/");

    await from_today(page, "Money", "Budget", [{ link: "Fixed payments" }]);
    await expect(page.getByText("The EMI on the card's page: one entry, counted once.")).toBeVisible();
    await page.getByRole("button", { name: "Add a fixed payment" }).click();
    const add = page.getByRole("form", { name: "Add a fixed payment" });
    await add.getByLabel("Name").fill("AC EMI");
    await add.getByLabel("Amount (₹)").fill("3,815");
    await add.getByLabel("Day of the month").fill("13");
    await add.getByRole("button", { name: "Add", exact: true }).click();
    await expect(add.getByRole("alert")).toHaveText("This looks like the EMI “AC” on Example Card, ₹3,815 a month, which is already here. Adding both would count it twice.");
    await tall(add.getByRole("button", { name: "Both are real, save" }));
    await add.getByRole("button", { name: "Cancel" }).click();
    await expect(page.getByRole("heading", { name: "AC EMI" })).toHaveCount(0);

    await page.getByRole("link", { name: "joy, today" }).first().click();
    const pair = page.getByRole("article", { name: "₹20 looks recorded twice" });
    await reviewUntil(page, pair);
    await tall(pair.getByRole("button", { name: "Both are real" }));
    await tall(pair.getByRole("button", { name: "Remove the one typed by hand" }));
    await pair.getByRole("button", { name: "Remove the one typed by hand" }).click();
    await pair.getByRole("button", { name: "Tap again to remove it" }).click();
    await expect(pair).toHaveCount(0);
  });

  test("batch A: add a card, its settings, a charge not posted yet, and delete it (refused while it pays a payment)", async ({ page }) => {
    await register(page, uniqueName("reachc"));
    await page.goto("/");

    await from_today(page, "Money", "Cards", []);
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

    // The carousel: a second card comes to the front in one tap, and its figures with it.
    await post(page, "/api/card/create", { card_name: "Second Card", card_bank: "Bank", card_primary_color: [20, 60, 120], card_secondary_color: [10, 20, 60], last_4_digits: null, statement_day: 5, due_day: 25 });
    await page.reload();
    const deck = page.getByRole("region", { name: "Your cards" });
    const next = deck.getByRole("button", { name: "Next card" });
    await tall(next);
    const figures = page.getByRole("main").getByRole("listitem");
    const first = (await figures.first().textContent())!.includes("Reach Card") ? "Second Card" : "Reach Card";
    await (await next.isEnabled() ? next : deck.getByRole("button", { name: "Previous card" })).click();
    await expect(figures.first()).toContainText(first);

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
    await post(page, "/api/plan/commitment/create", { label: "Streaming", amount_paise: 64_900, day_of_month: 10, category: "bills", frequency: "monthly", card_id: cardId });
    await page.getByRole("button", { name: "Edit card" }).click();
    const del = page.getByRole("button", { name: "Delete card" });
    await tall(del);
    await del.click();
    await page.getByRole("button", { name: /Delete this card\?/ }).click();
    await expect(page.getByRole("alert").filter({ hasText: "Streaming is paid by this card" })).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`/money/cards/${cardId}$`));
  });
});
