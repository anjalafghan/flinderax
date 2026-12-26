import { type Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { IST, post, seedGold } from "./gold";
import { register, reviewUntil, startJar, uniqueName } from "./helpers";

// Round 2 mounted, on a phone (375 x 812): Today's pots, the fixed payments editor, "Just spending"
// with its Undo, an HDFC row re-filed as a date, a pasted bank text, and at 375 px on every new or
// changed page: no sideways scroll and every tap target at least 44 px. Same synthetic data as
// money.spec.ts.

const PHONE = { width: 375, height: 812 };

/** Today in India as dd/mm/yy, the way an HDFC text writes it. */
function today_ddmmyy() {
  const [y, m, d] = new Intl.DateTimeFormat("en-CA", { timeZone: IST, year: "numeric", month: "2-digit", day: "2-digit" }).format(new Date()).split("-");
  return `${d}/${m}/${y!.slice(2)}`;
}

const hdfcText = (rs: string, to: string, ref: string) => `Sent Rs.${rs} From HDFC Bank A/C *1111 To ${to} On ${today_ddmmyy()} Ref ${ref}`;

async function setUp(page: Page, opts: { dates?: boolean } = {}) {
  await page.setViewportSize(PHONE);
  await register(page, uniqueName("r2"));
  const seeded = await seedGold(page.request);
  if (opts.dates) {
    // A jar with a budget this month is what gives Today a Dates pot.
    await startJar(page);
    await post(page.request, "/api/dates/budget", { amount: "16,000", back: "/joy/kept" });
  }
  return seeded;
}

/** The day of the month in India, to pick a payment day still ahead in this pay period. */
const istDay = () => Number(new Intl.DateTimeFormat("en-CA", { timeZone: IST, day: "2-digit" }).format(new Date()));

/** No sideways scroll: the page is no wider than the phone. */
async function expectNoSidewaysScroll(page: Page, where: string) {
  const wide = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth, client: document.documentElement.clientWidth }));
  expect(wide.scroll, `${where} scrolls sideways (${wide.scroll} > ${wide.client})`).toBeLessThanOrEqual(PHONE.width);
}

/**
 * Every visible control is at least 44 px high and wide. A link inside a sentence (display: inline)
 * is part of its text and is left out; so is anything hidden or disabled-by-layout (zero size).
 */
async function expectTapTargets(page: Page, where: string) {
  const small = await page.evaluate(() => {
    const out: string[] = [];
    const controls = document.querySelectorAll<HTMLElement>("a[href], button, select, textarea, input:not([type=hidden]):not([type=file]), [role=button], [role=tab], summary");
    for (const el of controls) {
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      if (r.width === 0 || r.height === 0 || style.visibility === "hidden" || style.display === "none") continue;
      if (style.display === "inline" && el.tagName === "A") continue;
      // A checkbox or radio is tapped through its label: judge the label.
      const box = el instanceof HTMLInputElement && (el.type === "checkbox" || el.type === "radio") ? (el.closest("label") ?? el).getBoundingClientRect() : r;
      if (box.height < 43.5 || box.width < 43.5) {
        const name = el.getAttribute("aria-label") ?? el.textContent?.trim().slice(0, 40) ?? el.id;
        out.push(`${el.tagName.toLowerCase()} "${name}" ${Math.round(box.width)}x${Math.round(box.height)}`);
      }
    }
    return out;
  });
  expect(small, `${where}: tap targets under 44 px`).toEqual([]);
}

const nowText = async (page: Page, name: RegExp) => (await page.getByRole("link", { name }).first().textContent())!;
const rupees = (s: string) => Number(s.replace(/[^\d]/g, ""));

test("Today shows safe to spend and the Myself and Dates pots, at 375 px", async ({ page }) => {
  await setUp(page, { dates: true });
  await page.goto("/");
  await page.getByRole("button", { name: /Pots and payments/ }).click();
  await expect(page.getByRole("heading", { name: "Safe to spend" })).toBeVisible();
  await expect(page.getByRole("link", { name: /^Myself:/ })).toBeVisible();
  await expect(page.getByRole("link", { name: /^Dates:/ })).toBeVisible();
  await expectNoSidewaysScroll(page, "Today");
  await expectTapTargets(page, "Today");
});

test("Money and its pages fit a phone: Accounts, Budget, Fixed payments, Goals, Pay and settings", async ({ page }) => {
  await setUp(page);
  await page.goto("/money");
  await expect(page.getByRole("navigation", { name: "Money pages" })).toBeVisible();
  await expectNoSidewaysScroll(page, "Money");
  await expectTapTargets(page, "Money");
  await page.goto("/money/accounts");
  await expectNoSidewaysScroll(page, "Accounts");
  await expectTapTargets(page, "Accounts");
  await page.goto("/money/budget");
  await expectNoSidewaysScroll(page, "Budget");
  await expectTapTargets(page, "Budget");

  await expect(page.getByRole("heading", { name: "Fixed payments", level: 2, exact: true })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Rent" })).toBeVisible();
  await expectNoSidewaysScroll(page, "Fixed payments");
  await expectTapTargets(page, "Fixed payments");
  // The form open is the widest thing the page has.
  await page.getByRole("button", { name: "Add a fixed payment" }).click();
  await expect(page.getByRole("form", { name: "Add a fixed payment" })).toBeVisible();
  await expectNoSidewaysScroll(page, "Fixed payments form");
  await expectTapTargets(page, "Fixed payments form");

  await page.goto("/money/goals");
  await expect(page.getByRole("heading", { name: "Goals", level: 2, exact: true })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Backup" }).first()).toBeVisible();
  await expectNoSidewaysScroll(page, "Goals");
  await expectTapTargets(page, "Goals");
  await page.getByRole("button", { name: /Add a goal|New goal/ }).first().click();
  await expectNoSidewaysScroll(page, "Goals form");
  await expectTapTargets(page, "Goals form");

  await page.goto("/money/plan");
  await expect(page.getByRole("heading", { name: "Pay and settings", level: 2, exact: true })).toBeVisible();
  await expect(page.getByText("Salary").first()).toBeVisible();
  await expectNoSidewaysScroll(page, "Pay and settings");
  await expectTapTargets(page, "Pay and settings");
});

test("old budget addresses take you to the corresponding section, including an old fragment", async ({ page }) => {
  await setUp(page);
  for (const [address, section, heading] of [
    ["goals", "goals", "Goals"],
    ["fixed", "bills", "Bills and fixed payments"],
    ["fixed#old-payment", "bills", "Bills and fixed payments"],
    ["plan", "pay", "Pay and settings"],
  ] as const) {
    await page.goto(`/money/${address}`);
    await expect(page).toHaveURL(new RegExp(`/money/budget#${section}$`));
    await expect(page.getByRole("button", { name: "Edit Salary" })).toBeVisible();
    await expect(page.getByRole("heading", { name: heading, exact: true })).toBeInViewport({ ratio: 1 });
  }
});

test("a fixed payment added and edited shows in Today's Needs line", async ({ page }) => {
  await setUp(page);
  await page.goto("/");
  await page.getByRole("button", { name: /Pots and payments/ }).click();
  await expect(page.getByRole("link", { name: /^Needs ₹/ })).toBeVisible();
  const before = rupees(await nowText(page, /^Needs ₹/));

  // A day still to come in this pay period (payday is the 30th; Rent's and SIP's days have passed).
  const d = istDay();
  const day = String(d <= 28 ? d + 1 : d === 29 ? 30 : 5);
  await page.goto("/money/budget");
  await page.getByRole("button", { name: "Add a fixed payment" }).first().click();
  const add = page.getByRole("form", { name: "Add a fixed payment" });
  await add.getByLabel("Name").fill("Gym");
  await add.getByLabel("Amount (₹)").fill("1,000");
  await add.getByLabel("Day of the month").fill(day);
  await add.getByLabel("Paid by").selectOption({ label: "HDFC" });
  await add.getByRole("button", { name: "Add" }).click();
  await expect(add).toHaveCount(0);
  await page.goto("/");
  await page.getByRole("button", { name: /Pots and payments/ }).click();
  await expect.poll(async () => rupees(await nowText(page, /^Needs ₹/))).toBe(before + 1000);

  // Edited to ₹2,000: Today follows, with no stale figure.
  await page.goto("/money/fixed");
  const gym = page.getByRole("listitem").filter({ hasText: "Gym" });
  await gym.getByRole("button", { name: "Change Gym" }).click();
  const form = page.getByRole("form", { name: "Edit Gym" });
  await form.getByLabel("Amount (₹)").fill("2,000");
  await form.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("form", { name: "Edit Gym" })).toHaveCount(0);
  await page.goto("/");
  await page.getByRole("button", { name: /Pots and payments/ }).click();
  await expect.poll(async () => rupees(await nowText(page, /^Needs ₹/))).toBe(before + 2000);
});

test("Just spending from Kotak, then Undo from the toast, opens the question again", async ({ page }) => {
  const { gold } = await setUp(page);
  await page.goto("/money");
  const question = page.locator("article").filter({ hasText: new RegExp(`₹31,870 to .* on ${gold.short}\\. What was it\\?`) });
  await reviewUntil(page, question);
  const [answered] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/money/questions/answer")),
    question.getByRole("button", { name: "Just spending" }).click(),
  ]);
  expect(answered.ok(), await answered.text()).toBe(true);
  await expect(question.getByRole("button", { name: "Just spending" })).toHaveCount(0);

  const [cleared] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/money/questions/clear")),
    page.getByRole("status").getByRole("button", { name: "Undo" }).click(),
  ]);
  expect(cleared.ok(), await cleared.text()).toBe(true);
  const open = page.locator("article").filter({ hasText: new RegExp(`₹31,870 to .* on ${gold.short}\\. What was it\\?`) });
  await reviewUntil(page, open);
  await expect(open.getByRole("button", { name: "Just spending" })).toBeVisible();
});

test("an HDFC row is re-filed as a date from its picker; Transactions fits a phone", async ({ page }) => {
  await setUp(page);
  await post(page.request, "/api/ingest/parse", { text: hdfcText("450.00", "CAFE ZED", "430512300101") });
  await page.goto("/money/transactions");
  // The month's list (the breakdown above it names payees too).
  const row = page.getByRole("list", { name: "Transactions" }).getByRole("listitem", { name: /cafe zed/i });
  await expect(row).toBeVisible();
  // The five pots and the category chips under Just spending, behind the row's category.
  const cell = row.getByRole("button", { name: /^cafe zed,/i });
  const sheet = page.getByRole("dialog");
  await cell.click();
  const pots = sheet.getByRole("group", { name: /What was it\?/ });
  for (const name of ["Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested"]) await expect(pots.getByRole("button", { name })).toBeVisible();
  await expectNoSidewaysScroll(page, "Transactions");
  await expectTapTargets(page, "Transactions");

  const [filed] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/ingest/transactions/update")),
    pots.getByRole("button", { name: "A date" }).click(),
  ]);
  expect(filed.ok(), await filed.text()).toBe(true);
  // Filed, and locked as filed by hand; the server has it as Dates.
  await expect(sheet).toHaveCount(0);
  await expect(cell).toHaveAccessibleName(/, Dates$/);
  await cell.click();
  await expect(sheet.getByRole("img", { name: "Category fixed by hand" })).toBeVisible();
  const month = new Intl.DateTimeFormat("en-CA", { timeZone: IST, year: "numeric", month: "2-digit" }).format(new Date()).slice(0, 7);
  const rows = (await (await page.request.get(`/api/ingest/transactions?month=${month}`)).json()) as { merchant: string | null; note: string | null; category: string }[];
  const cafe = rows.find((r) => /cafe zed/i.test(`${r.merchant ?? ""} ${r.note ?? ""}`));
  expect(cafe?.category).toBe("dates");
});

test("a pasted HDFC text becomes a row in Transactions", async ({ page }) => {
  await setUp(page);
  await page.goto("/money");
  await page.getByRole("textbox", { name: "Bank text" }).fill(hdfcText("250.00", "TEA POINT", "430512300202"));
  await page.getByRole("button", { name: "Read", exact: true }).click();
  await expect(page.getByText(/^Added: .*₹250/)).toBeVisible();
  await page.goto("/money/transactions");
  await expect(page.getByRole("list", { name: "Transactions" }).getByRole("listitem", { name: /tea point/i })).toBeVisible();
});

test("a text joy can't read is listed with a way to dismiss it", async ({ page }) => {
  await setUp(page);
  // Only a text from the phone's webhook is kept as unread (a paste answers on the spot).
  const { key } = await post(page.request, "/api/ingest/key/rotate", {});
  const sent = await page.request.post("/api/hook/ingest", { headers: { "x-ingest-key": key }, data: { text: "Statement of your account is ready for download. Visit the branch." } });
  expect(sent.ok(), await sent.text()).toBe(true);
  await page.goto("/money");
  const unread = page.getByText(/^Joy couldn't read this text from/);
  await reviewUntil(page, unread);
  await expectNoSidewaysScroll(page, "Money with an unread text");
  await page.getByRole("button", { name: /Dismiss/ }).first().click();
  await expect(unread).toHaveCount(0);
});
