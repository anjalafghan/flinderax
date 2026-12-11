import { type APIRequestContext } from "@playwright/test";
import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// The gold fixture, seeded through the API: HDFC ₹35,000 (spending) and Kotak ₹19,424 (reserve),
// Kotak promising Emergency ₹20,000 and Backup ₹7,303 (the fixture's Backup ₹6,345 plus its
// ₹958 Insurance set-aside, which no route writes), and two Kotak debits two and three days ago:
// ₹2,450 and ₹32,910. Kotak is ₹7,879 short.

const IST = "Asia/Kolkata";
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** The day `back` days ago in India: its parts. */
function daysAgo(back: number) {
  const d = new Date(Date.now() - back * 86_400_000);
  const [y, m, day] = new Intl.DateTimeFormat("en-CA", { timeZone: IST, year: "numeric", month: "2-digit", day: "2-digit" }).format(d).split("-").map(Number);
  const mon = MONTHS[m! - 1]!;
  return { sms: `${String(day).padStart(2, "0")}${mon}${String(y).slice(2)}`, short: `${day} ${mon}` };
}

async function post(request: APIRequestContext, path: string, data: unknown) {
  const r = await request.post(path, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), `${path}: ${await r.text()}`).toBe(true);
  return r.json();
}

async function seedGold(request: APIRequestContext) {
  const hdfc = (await post(request, "/api/account/create", { name: "HDFC", kind: "bank", role: "spending", last_4_digits: "1111", balance: "35,000" })).account_id;
  const kotak = (await post(request, "/api/account/create", { name: "Kotak", kind: "bank", role: "reserve", last_4_digits: "2222", balance: "19,424" })).account_id;
  await post(request, "/api/plan/income/create", { label: "Salary", amount_paise: 9_500_000, day_of_month: 30, account_id: hdfc });
  const em = (await post(request, "/api/goals/create", { name: "Emergency", kind: "emergency", target_paise: 3_000_000, priority: 1, bucket: "needs" })).goal_id;
  const bk = (await post(request, "/api/goals/create", { name: "Backup", kind: "emergency", target_paise: 10_000_000, priority: 2, bucket: "needs" })).goal_id;
  await post(request, "/api/goals/contribute", { goal_id: em, amount_paise: 2_000_000 });
  await post(request, "/api/goals/contribute", { goal_id: bk, amount_paise: 730_300 });
  const gift = daysAgo(3);
  const gold = daysAgo(2);
  await post(request, "/api/ingest/parse", { text: `Rs.2,450.00 debited from A/c X2222 on ${gift.sms} 10:00 trf to MERCHANT A Refno 430512340101.` });
  await post(request, "/api/ingest/parse", { text: `Rs.32,910.00 debited from A/c X2222 on ${gold.sms} 10:00 trf to MERCHANT B Refno 430512340102.` });
  return { kotak, gold };
}

test("Kotak's gap, explained, answered and gone; a typed balance is checked", async ({ page }) => {
  await register(page, uniqueName("money"));
  const { kotak, gold } = await seedGold(page.request);

  await page.goto("/money");
  const account = page.locator(`#account-${kotak}`);
  await expect(account.getByText("₹7,879 short")).toBeVisible();
  await expect(account.getByText(`₹32,910 on ${gold.short} took ₹7,879 of goal money`)).toBeVisible();

  // Today says so too, in red, and links to the account.
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Left to spend this period" })).toBeVisible();
  await page.getByRole("link", { name: "Kotak is ₹7,879 short" }).click();
  await expect(page).toHaveURL(new RegExp(`/money#account-${kotak}$`));

  // Answer the ₹32,910 as Invested: it took goal money, the gap goes, a goal is drawn on.
  const question = page.locator("article").filter({ hasText: `₹32,910 left Kotak on ${gold.short}. What was it?` });
  const [answered] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/money/questions/answer")),
    question.getByRole("button", { name: "Invested" }).click(),
  ]);
  expect(answered.ok(), await answered.text()).toBe(true);
  await expect(account.getByText("₹7,879 short")).toHaveCount(0);
  await expect(page.getByText(/Back on track by/).first()).toBeVisible();

  // The bank app says ₹100 more than joy knew: typed in, the difference is shown.
  await account.getByRole("button", { name: "Set balance" }).click();
  await account.getByRole("textbox", { name: "Kotak balance" }).fill("19,524");
  await account.getByRole("button", { name: "Save" }).click();
  await expect(account.getByText("Kotak says ₹19,524; joy expected ₹19,424")).toBeVisible();
});
