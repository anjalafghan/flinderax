import { type APIRequestContext } from "@playwright/test";
import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";
import { sql, userId } from "./db";

// Treats: a jar filled by the month's move and a decided good week (written by the e2e-only
// fixture, F-I10), a ₹250 treat enjoyed and moved: the jar then holds ₹750.

async function post(request: APIRequestContext, path: string, data: unknown) {
  const r = await request.post(path, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), `${path}: ${await r.text()}`).toBe(true);
  return r.json();
}

const ymd = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

test("a good week unlocks a treat; enjoyed and moved, the jar holds the rest", async ({ page }) => {
  const name = uniqueName("treats");
  await register(page, name);
  // Payday 13 to 16 days ago (a day of the month up to 28), so a whole week of this pay period has ended.
  const now = new Date();
  let start = new Date(now);
  for (let back = 13; back <= 16; back += 1) {
    start = new Date(now.getFullYear(), now.getMonth(), now.getDate() - back);
    if (start.getDate() <= 28) break;
  }
  const hdfc = (await post(page.request, "/api/account/create", { name: "HDFC", kind: "bank", role: "spending", last_4_digits: "1111", balance: "1,50,000" })).account_id;
  const kotak = (await post(page.request, "/api/account/create", { name: "Kotak", kind: "bank", role: "reserve", last_4_digits: "2222", balance: "40,000" })).account_id;
  await post(page.request, "/api/plan/income/create", { label: "Salary", amount_paise: 9_500_000, day_of_month: start.getDate(), account_id: hdfc });
  await post(page.request, "/api/plan/settings/update", { spending_paise: 1_900_000, allocation_day: start.getDate(), recovery_months: 3 });
  await post(page.request, "/api/goals/create", { name: "Emergency", kind: "emergency", target_paise: 30_000_000, priority: 1, target_date: `${now.getFullYear() + 2}-01-01`, safety_net: true });

  const plan = await (await page.request.get("/api/dashboard/summary")).json();
  const key: string = plan.period.start;
  sql(`UPDATE user_settings SET treat_since = '${key}' WHERE user_id = '${userId(name)}'`);
  // The month's move fills the jar.
  const fresh = await (await page.request.get("/api/dashboard/summary")).json();
  await post(page.request, "/api/moves/record", { kind: "allocation", key, amount_paise: fresh.budget.allocation_paise, mode: "moved", from_account_id: hdfc, to_account_id: kotak });
  // The savings arrive: a treat is only ever paid from money the reserve really holds.
  await post(page.request, "/api/account/update_balance", { account_id: kotak, balance: "1,16,000" });
  // A decided good week: the first Monday of the pay period.
  const monday = new Date(`${key}T00:00:00`);
  while (monday.getDay() !== 1) monday.setDate(monday.getDate() + 1);
  sql(`INSERT INTO week_results (user_id, week_start, gym_days, healthy_days, gym_target, healthy_target, spent_paise, share_paise, good, created_at)
       VALUES ('${userId(name)}', '${ymd(monday)}', 3, 5, 3, 5, 0, 100000, 1, '2026-01-01T00:00:00Z')`);

  await page.goto("/me/treats");
  await expect(page.getByText("₹250 unlocked")).toBeVisible();
  await page.getByRole("button", { name: "Add a treat" }).click();
  await page.getByLabel("Treat name").last().fill("Treat A");
  await page.getByLabel("Cost in rupees").last().fill("250");
  await page.getByRole("button", { name: "Add treat" }).click();
  const row = page.getByRole("listitem", { name: "Treat A" });
  await row.getByRole("button", { name: "Enjoy it" }).click();
  await expect(page.getByText("Move ₹250 from Kotak to HDFC")).toBeVisible();
  await page.getByRole("button", { name: "I moved it" }).click();
  await expect(page.getByText(/₹750 in the jar/)).toBeVisible();
  await expect(page.getByText("Move ₹250 from Kotak to HDFC")).toHaveCount(0);
});
