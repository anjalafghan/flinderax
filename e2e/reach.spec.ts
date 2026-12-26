import type { Locator, Page } from "@playwright/test";

import { expect, test } from "./fixtures";
import { IST, seedGold } from "./gold";
import { PASSWORD, register, reviewUntil, startJar, uniqueName } from "./helpers";
import { aDateWithAKeepsake } from "./made";
import { LIMIT, tapper } from "./taps";

// A route lists every tap, including the button that opens the form. Its last locator is the
// already open field, view or action. Checking a Delete button stops before the confirmation.
const PHONE = { width: 375, height: 812 };
type Control = (page: Page) => Locator;
type Feature = [what: string, place: "Today" | "Money" | "Us" | "Me", tab: string | null, steps: Control[], control: Control];

const btn = (name: string | RegExp): Control => (p) => p.getByRole("main").getByRole("button", { name, exact: typeof name === "string" }).first();
const link = (name: string | RegExp): Control => (p) => p.getByRole("main").getByRole("link", { name, exact: typeof name === "string" }).first();
const form = (name: string): Control => (p) => p.getByRole("form", { name, exact: true });
const field = (name: string | RegExp): Control => (p) => p.getByLabel(name, { exact: typeof name === "string" });
const dialog = (name: string | RegExp): Control => (p) => p.getByRole("dialog", { name });
const action = (name: string): Control => (p) => p.getByRole("dialog").getByRole("button", { name, exact: true });

const FEATURES: Feature[] = [
  ["see the Goals box", "Today", null, [btn(/^Goals:/)], dialog("Goals")],
  ["see the Savings box", "Today", null, [btn(/^Savings:/)], dialog("Savings")],
  ["see where the money is", "Today", null, [], (p) => p.getByRole("main").getByRole("list", { name: "What it is kept for" })],
  ["answer what waits, one at a time", "Today", null, [], btn("Later, show the next one")],
  ["ask from Today whether you can afford something", "Today", null, [btn("Can I afford…?")], dialog("Can I afford…?")],
  // Money
  ["read a bank text", "Money", "Overview", [], btn("Read")],
  ["say what money that came in was", "Money", "Overview", [], btn("Save it")],
  ["see and change the payees joy remembers", "Money", "Spending", [link("Sort by payee")], (p) => p.getByRole("main").getByRole("region", { name: "Payees joy remembers" })],
  ["file several payments together", "Money", "Spending", [btn("Choose several")], btn("File")],
  ["add a payment", "Money", "Spending", [btn("Add a transaction")], form("Add a transaction")],
  ["fix a payment", "Money", "Spending", [btn(/^Tea stall,/)], form("Fix Tea stall")],
  ["file a bank payment", "Money", "Spending", [btn(/^Tea corner,/i)], action("Eating out")],
  ["delete a payment", "Money", "Spending", [btn(/^Tea stall,/)], action("Delete")],
  ["filter payments", "Money", "Spending", [btn("Filter")], field("Search payee or amount")],
  ["see spending by group", "Money", "Spending", [btn("Summary")], (p) => p.getByRole("region", { name: "This pay period" })],
  ["see bills on a month calendar", "Money", "Budget", [btn("Month")], (p) => p.getByRole("group", { name: /^Bills in / })],
  ["add a card", "Money", "Cards", [btn("Add a card")], form("Add a card")],
  ["edit a card", "Money", "Cards", [btn("Edit card")], form("Edit Example Card")],
  ["add a card charge", "Money", "Cards", [btn("Add a charge")], form("Add a charge not posted yet")],
  ["add a card EMI", "Money", "Cards", [btn("Add an EMI")], form("Add an EMI")],
  ["record what the card app says", "Money", "Cards", [btn("Type in figures")], form("Record today's figures")],
  ["add an account", "Money", "Accounts", [link("Add an account")], form("Add account")],
  ["edit an account", "Money", "Accounts", [btn("Edit HDFC")], form("Edit HDFC")],
  ["set an account's balance", "Money", "Accounts", [btn("Edit HDFC")], field("HDFC balance")],
  ["review household finances", "Money", "Budget", [link("Financial review")], (p) => p.getByRole("heading", { name: "Financial review", level: 1 })],
  ["edit financial assumptions", "Money", "Budget", [btn("Assumptions")], form("Financial assumptions")],
  ["ask whether you can afford something", "Money", "Budget", [btn("Can I afford…?")], dialog("Can I afford…?")],
  ["pause a want", "Money", "Budget", [btn("Edit want Want A")], action("Pause Want A")],
  ["take money back from a want", "Money", "Budget", [btn("Edit want Want A")], action("Take back from Want A")],
  ["mark a want bought", "Money", "Budget", [btn("Edit want Want A")], action("Bought Want A")],
  ["set a want's monthly amount", "Money", "Budget", [btn("Edit want Want A")], action("Save Want A a month")],
  ["add a fixed payment", "Money", "Budget", [btn("Add a fixed payment")], form("Add a fixed payment")],
  ["edit a fixed payment", "Money", "Budget", [btn("Change Rent")], form("Edit Rent")],
  ["delete a fixed payment", "Money", "Budget", [btn("Change Rent")], action("Delete")],
  ["add a goal", "Money", "Budget", [btn("Add a goal")], form("New goal")],
  ["edit a goal", "Money", "Budget", [btn("Edit goal Emergency")], form("Edit Emergency")],
  ["put money in a goal", "Money", "Budget", [btn("Edit goal Emergency")], action("Put money in Emergency")],
  ["archive a goal", "Money", "Budget", [btn("Edit goal Emergency")], action("Archive Emergency")],
  // The seed's Kotak is ₹6,839 short: what of it is funded and the ways it closes (ruling 2026-12-21-funded-money).
  ["see what of savings is funded and how a gap closes", "Money", "Budget", [btn("Ways to close it")], (p) => p.getByRole("main").getByRole("list", { name: "Ways to close Kotak's gap" })],
  ["add income", "Money", "Budget", [btn("Add income")], form("Add income")],
  ["edit income", "Money", "Budget", [btn("Edit Salary")], form("Edit Salary")],
  ["remove income", "Money", "Budget", [btn("Edit Salary")], action("Remove Salary")],
  ["change a money setting", "Money", "Budget", [btn(/^Months start on the 1st/)], action("Save")],
  ["find accounts from Pay and settings", "Money", "Budget", [], link("Money › Accounts")],
  // Me
  ["tick off a habit", "Today", null, [], btn("Stretch today")],
  ["adjust a habit for today", "Today", null, [(p) => p.getByText("Adjust today", { exact: true })], btn("Rest today")],
  ["add a habit", "Me", "Habits", [btn("Add habit")], field("Habit name")],
  ["plan a habit's days", "Me", "Habits", [btn("Edit Stretch"), (p) => p.getByText("Preferred days & short version", { exact: true })], field("Short version")],
  ["pause a habit", "Me", "Habits", [btn("Edit Stretch")], btn("Pause habit")],
  ["set work hours", "Me", "Habits", [(p) => p.getByText(/^Work & commute/)], btn("Save hours")],
  ["tick a gym day", "Me", "This week", [], btn("Gym on Monday")],
  ["see the year of gym days", "Me", "This week", [], (p) => p.getByRole("region", { name: "The year" })],
  ["set the week's targets", "Me", "This week", [btn("Change targets")], form("Weekly targets")],
  ["start the treat jar", "Me", "Treats", [], btn("Start the treat jar")],
  ["edit a treat", "Me", "Treats", [btn(/Treat A/)], field("Treat name")],
  ["add a weight", "Me", "Health", [btn("Add weight")], form("Add weight")],
  ["add a waist", "Me", "Health", [btn("Add waist")], form("Add waist")],
  ["add a check-up", "Me", "Health", [], btn("Add check-up")],
  ["delete a reading", "Me", "Health", [(p) => p.getByRole("list", { name: "Recent weight readings" }).getByRole("button", { name: /kg/ })], action("Delete")],
  ["download my data", "Me", "Settings", [btn(/^Your data/)], btn("Download my data")],
  ["make a token", "Me", "Settings", [btn(/^Claude connector/)], btn("Make a token")],
  ["get the calendar link", "Me", "Settings", [btn(/^Calendar link/)], btn("Copy the calendar link")],
  ["make a new calendar link", "Me", "Settings", [btn(/^Calendar link/)], btn("Make a new calendar link")],
  ["change my password", "Me", "Settings", [btn(/^Password and sessions/)], btn("Change password")],
  ["sign out on every device", "Me", "Settings", [btn(/^Password and sessions/)], btn("Sign out on every device")],
  ["sign out", "Me", "Settings", [], btn("Sign out")],
];

const picnic = btn(/^Lake picnic/);
const picnicCard = (p: Page) => p.getByRole("article", { name: "Lake picnic" });
const picnicField = (name: string | RegExp): Control => (p) => picnicCard(p).getByLabel(name);
const regular = link(/^Park walk:/);
const person = link(/Person A/);
const US: Feature[] = [
  ["write a slip", "Us", "Slips", [link("Write a slip")], field("The idea")],
  ["change a slip", "Us", "Slips", [link(/Paper boats/)], field("The idea")],
  ["plan a slip", "Us", "Slips", [btn(/Plan “Paper boats”/)], dialog("Paper boats")],
  ["take a slip out", "Us", "Slips", [], btn("Take out “Paper boats”")],
  ["put a slip back", "Us", "Slips", [], btn("Put “Lanterns” back in the jar")],
  ["mark a day", "Us", "Kept", [btn(/Mark a day/)], field("What happened?")],
  ["change a kept date's day", "Us", "Kept", [picnic], picnicField("The day it happened")],
  ["change a kept date's time", "Us", "Kept", [picnic], picnicField("When is it?")],
  ["change a kept date's cost", "Us", "Kept", [picnic], picnicField(/^What did the plan itself cost/)],
  ["write a private line", "Us", "Kept", [picnic], picnicField(/^My private line about Lake picnic/)],
  ["add a photo", "Us", "Kept", [picnic], (p) => picnicCard(p).locator("label").filter({ hasText: "Add more photos" })],
  ["remove a kept date", "Us", "Kept", [picnic], (p) => picnicCard(p).getByRole("button", { name: /Remove from Kept/ })],
  ["edit a regular", "Us", "Regulars", [regular], form("Edit this regular")],
  ["change a night's amount", "Us", "Regulars", [regular], (p) => p.locator(".rs-night").getByLabel("Spent")],
  ["stop tracking a regular", "Us", "Regulars", [regular], btn("Stop tracking this regular")],
  ["check in for Middle", "Us", "Middle", [(p) => p.getByText("Check in for tonight", { exact: true })], (p) => p.getByRole("group", { name: "Energy" })],
  ["open a year's photo", "Us", "Year", [btn(/^Open photo .*Lake picnic/)], dialog("Photos")],
  ["play the year's story", "Us", "Year", [btn("Play our year")], dialog(/Our .*the story/)],
  ["add a person", "Us", "People", [btn("Add a person")], btn("Add person")],
  ["add a person's date", "Us", "People", [person], form("Add a date")],
  ["edit a person's date", "Us", "People", [person], form("Edit birthday")],
  ["remember a fact", "Us", "People", [person], field("Something to remember")],
  ["add a follow-up", "Us", "People", [person], field("What to follow up")],
];

async function from_today(page: Page, place: Feature[1], tab: string | null, steps: Control[]): Promise<number> {
  await page.getByRole("link", { name: "joy, today" }).first().click();
  await expect(page.getByRole("heading", { name: "Today", level: 1 })).toBeVisible();
  const taps = tapper(page);
  if (place === "Today") {
    const details = page.getByRole("button", { name: /Pots and payments/ });
    if (await details.getAttribute("aria-expanded") === "false") await taps.tap(details);
  } else {
    await taps.tap(page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: place, exact: true }));
  }
  // The tab already lit on entry costs no extra tap.
  if (tab) {
    const link = page.getByRole("navigation", { name: `${place} pages` }).getByRole("link", { name: tab, exact: true });
    if ((await link.getAttribute("aria-current")) !== "page") await taps.tap(link);
  }
  for (const step of steps) await taps.tap(step(page));
  return taps.count();
}

async function checkRoutes(page: Page, routes: Feature[]) {
  page.setDefaultTimeout(5_000);
  const deep: string[] = [];
  for (const [what, place, tab, steps, control] of routes) {
    await test.step(what, async () => {
      const count = await from_today(page, place, tab, steps);
      if (count > LIMIT) deep.push(`${what}: ${count}`);
      await expect.soft(control(page), what).toBeVisible();
      // Leave the next route a clean start, including after a native Dates dialog.
      const modal = page.getByRole("dialog");
      if (await modal.isVisible()) {
        await page.keyboard.press("Escape");
        await expect(modal).toHaveCount(0);
      }
    });
  }
  expect(deep, `features past ${LIMIT} taps`).toEqual([]);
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
  test.beforeEach(async ({ page }) => { await page.setViewportSize(PHONE); });

  // In parts, side by side: together they are the longest walk in the suite. Every row is in exactly one.
  const PARTS = 6;
  for (let part = 0; part < PARTS; part++) test(`money, me and today (${part + 1} of ${PARTS})`, async ({ page }) => {
    test.setTimeout(120_000);
    await register(page, uniqueName("reach"));
    await seedGold(page.request);
    const card = await page.request.post("/api/card/create", {
      data: { card_name: "Example Card", card_bank: "Example Bank", card_primary_color: [0, 0, 0], card_secondary_color: [255, 255, 255], last_4_digits: "4242", credit_limit_paise: 10_000_000 },
      headers: { "X-Joy": "1" },
    });
    expect(card.ok()).toBe(true);
    // Money that came into HDFC that nothing explains asks "What was it?" (S7-T13).
    const today = new Date().toLocaleDateString("en-CA", { timeZone: IST });
    const d = new Date(today + "T12:00:00");
    const day = `${String(d.getDate()).padStart(2, "0")}-${d.toLocaleString("en-GB", { month: "short" }).toUpperCase()}-${String(d.getFullYear()).slice(2)}`;
    await post(page, "/api/ingest/parse", { text: `Update! INR 5,000.00 deposited in HDFC Bank A/c XX1111 on ${day} for NEFT Cr-UTIB0000052-ZERODHA BROKING LIMITED-DSCNB A/C-EXAMPLE PERSON-AXNPN35239006893.` });
    // One correction, so there is a remembered payee.
    const tea = await post(page, "/api/ingest/parse", { text: `Sent Rs.40.00 From HDFC Bank A/C *1111 To TEA CORNER On ${String(d.getDate()).padStart(2, "0")}/${String(d.getMonth() + 1).padStart(2, "0")}/${String(d.getFullYear()).slice(2)} Ref 612345670001 Not You?` });
    await post(page, "/api/ingest/transactions/update", { txn_id: tea.transaction.txn_id, category: "food" });
    const { account_id } = await post(page, "/api/account/create", { name: "Wallet", kind: "cash", balance: "1000" });
    await post(page, "/api/ingest/transactions/create", { account_id, occurred_on: today, direction: "debit", amount: "120", merchant: "Tea stall", category: "food" });
    await post(page, "/api/health/add", { kind: "weight", measured_on: today, value: "70.5" });
    await post(page, "/api/treats/create", { name: "Treat A", kind: "free", unlock_weeks: 1 });
    await post(page, "/api/week/habits", { action: "create", name: "Stretch", target: 3, from_dates: false });
    await page.goto("/");
    await checkRoutes(page, FEATURES.filter((_, i) => i % PARTS === part));
  });

  const JAR_PARTS = 3;
  for (let part = 0; part < JAR_PARTS; part++) test(`Us and People (${part + 1} of ${JAR_PARTS})`, async ({ page, partner }) => {
    test.setTimeout(120_000);
    await register(page, uniqueName("reachus"));
    await startJar(page);
    const { code } = await post(page, "/api/couple/invite", {});
    await register(partner, uniqueName("reachpartner"));
    await post(partner, "/api/couple/join", { code });

    const slip = { est_cost: "0", setting: "home", duration: "short", energy: "low" };
    await post(page, "/api/dates/slips", { ...slip, title: "Lanterns" });
    const { groups } = await (await page.request.get("/api/dates/slips")).json();
    const lanterns = groups.flatMap((g: { items: { id: number; title: string }[] }) => g.items).find((a: { title: string }) => a.title === "Lanterns");
    await post(page, `/api/dates/slips/${lanterns.id}/archive`, {});
    await post(page, "/api/dates/slips", { ...slip, title: "Paper boats" });

    // The Year tab opens last year in January. Pick a finished date that's always a folded diary row.
    const [y, m] = new Date().toLocaleDateString("en-CA", { timeZone: IST }).split("-");
    const year = Number(y) - (m === "01" ? 1 : 0);
    const kept = await post(page, "/api/dates/history/custom", { title: "Lake picnic", on: `${year}-01-02`, place: "", note: "", setting: "" });
    const id = kept.to.split("#k").pop();
    const photo = await page.screenshot({ type: "jpeg", clip: { x: 0, y: 0, width: 32, height: 32 } });
    const upload = await page.request.post(`/api/dates/history/${id}/photo`, {
      headers: { "X-Joy": "1" },
      multipart: { photo: { name: "picnic.jpg", mimeType: "image/jpeg", buffer: photo } },
    });
    expect(upload.ok(), await upload.text()).toBe(true);
    const night = await post(page, "/api/dates/regulars", { title: "Park walk", days: [2, 4], cost: "100" });
    await post(page, `/api/dates/regulars/${night.to.split("/").pop()}/went`, { day: `${year}-01-05`, amount: "100" });
    const { people } = await post(page, "/api/people/create", { name: "Person A", every_days: 30 });
    await post(page, "/api/people/dates/create", { person_id: people[0].person_id, kind: "birthday", month: 3, day: 4 });
    await page.goto("/");
    await checkRoutes(page, US.filter((_, i) => i % JAR_PARTS === part));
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
    await from_today(page, "Us", "Kept", [btn(/An evening walk/)]);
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
    await expect(page.getByRole("link", { name: /Person A/ })).toBeVisible();
    await from_today(page, "Us", "People", [link(/Person A/)]);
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
    const tea = list.getByRole("button", { name: /^Tea stall,/ });
    await tall(tea);
    await tea.click();
    const sheet = page.getByRole("dialog");
    const remember = sheet.getByRole("checkbox", { name: "Remember for this payee" });
    await expect(remember).toBeVisible();
    await tall(sheet.locator("label", { hasText: "Remember for this payee" }));
    const fix = sheet.getByRole("form", { name: "Fix Tea stall" });
    await fix.getByLabel("Amount (₹)").fill("150");
    await tall(fix.getByRole("button", { name: "Save", exact: true }));
    await fix.getByRole("button", { name: "Save", exact: true }).click();
    await expect(sheet).toHaveCount(0);
    await expect(tea).toHaveAccessibleName("Tea stall, ₹150, Eating out");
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

    await from_today(page, "Money", "Cards", [link(/Near Card/)]);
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

    await from_today(page, "Money", "Budget", []);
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
    await page.getByRole("button", { name: "Clear this charge?" }).click();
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
