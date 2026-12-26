import { type APIRequestContext } from "@playwright/test";
import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// This week: last week is still editable (F-I10: the app's clock is never moved), so ticking the
// gym three days and eating well five days of last week makes it a good week, and its
// end-of-week words are shown.

async function post(request: APIRequestContext, path: string, data: unknown) {
  const r = await request.post(path, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), `${path}: ${await r.text()}`).toBe(true);
  return r.json();
}

test("ticking last week's gym and food days makes it a good week", async ({ page }) => {
  await register(page, uniqueName("week"));
  const hdfc = (await post(page.request, "/api/account/create", { name: "HDFC", kind: "bank", role: "spending", last_4_digits: "1111", balance: "1,50,000" })).account_id;
  await post(page.request, "/api/plan/income/create", { label: "Salary", amount_paise: 9_500_000, day_of_month: 1, account_id: hdfc });

  await page.goto("/me/week");
  const last = page.getByRole("region", { name: "Last week" });
  await expect(page.getByRole("heading", { name: "Last week" })).toBeVisible();
  const days = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"];
  for (const d of days.slice(0, 3)) {
    await last.getByRole("button", { name: `Gym on ${d}` }).click();
    await expect(last.getByRole("button", { name: `Gym on ${d}` })).toHaveAttribute("aria-pressed", "true");
  }
  for (const d of days) {
    await last.getByRole("button", { name: `Ate healthy on ${d}` }).click();
    await expect(last.getByRole("button", { name: `Ate healthy on ${d}` })).toHaveAttribute("aria-pressed", "true");
  }
  await expect(page.getByText(/^3 of 3 this week/)).toBeVisible();
});
