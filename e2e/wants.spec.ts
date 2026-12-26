import { type APIRequestContext, type Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// Wants as envelopes, seeded through the API: HDFC ₹1,50,000 (spending), Kotak ₹40,000 (reserve),
// salary on the 30th, a ₹11,000 wants allowance, and two envelopes of ₹3,000 a month: Want A
// (₹15,000, nothing in it yet) and Want B (₹10,000, ₹5,000 in it), A first.

async function post(request: APIRequestContext, path: string, data: unknown) {
  const r = await request.post(path, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), `${path}: ${await r.text()}`).toBe(true);
  return r.json();
}

async function seedWants(request: APIRequestContext) {
  const hdfc = (await post(request, "/api/account/create", { name: "HDFC", kind: "bank", role: "spending", last_4_digits: "1111", balance: "1,50,000" })).account_id;
  await post(request, "/api/account/create", { name: "Kotak", kind: "bank", role: "reserve", last_4_digits: "2222", balance: "40,000" });
  await post(request, "/api/plan/income/create", { label: "Salary", amount_paise: 9_500_000, day_of_month: 30, account_id: hdfc });
  await post(request, "/api/plan/settings/update", { spending_paise: 1_100_000, allocation_day: 2, recovery_months: 3 });
  const year = new Date().getFullYear() + 1;
  await post(request, "/api/goals/create", { name: "Want A", kind: "custom", target_paise: 1_500_000, priority: 1, bucket: "wants", target_date: `${year}-06-01`, monthly_paise: 300_000 });
  const b = (await post(request, "/api/goals/create", { name: "Want B", kind: "custom", target_paise: 1_000_000, priority: 2, bucket: "wants", target_date: `${year}-03-01`, monthly_paise: 300_000 })).goal_id;
  await post(request, "/api/goals/contribute", { goal_id: b, amount_paise: 500_000 });
}

/** The Personal line of the wants, in paise. */
async function personal(page: Page): Promise<number> {
  const row = page.getByRole("list", { name: "This month's wants" }).getByRole("listitem").filter({ hasText: "Personal" }).last();
  const text = (await row.locator("span").last().textContent()) ?? "";
  return Number(text.replace(/[₹,]/g, "")) * 100;
}

test("envelopes: reorder, afford by pausing, take back and move it to personal money", async ({ page }) => {
  await register(page, uniqueName("wants"));
  await seedWants(page.request);
  await page.goto("/money/budget");
  const envelopes = page.getByRole("list", { name: "Envelopes" });
  await expect(envelopes.getByRole("listitem")).toHaveCount(2);
  await expect(envelopes.getByRole("listitem").first()).toHaveAccessibleName("Want A");

  // B goes above A.
  await envelopes.getByRole("button", { name: "Edit want Want B" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Move Want B up" }).click();
  // The sheet stays open after a move.
  await expect(page.getByRole("dialog").getByRole("button", { name: "Move Want B up" })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(envelopes.getByRole("listitem").first()).toHaveAccessibleName("Want B");

  // ₹4,000 now fits if the last envelope, A now, is paused; "Do this" pauses it.
  await page.getByRole("button", { name: "Can I afford…?" }).click();
  const afford = page.getByRole("dialog", { name: "Can I afford…?" });
  await afford.getByRole("textbox", { name: "Price" }).fill("4,000");
  await afford.getByRole("button", { name: "Ask" }).click();
  await expect(afford.getByText("Fits if you pause Want A")).toBeVisible();
  await afford.getByRole("button", { name: "Do this" }).click();
  await expect(afford).toHaveCount(0);
  await expect(envelopes.getByRole("listitem", { name: "Want A" }).getByText("Paused", { exact: true })).toBeVisible();

  // ₹1,000 taken back out of B: the confirmation, the take back listed, then "I moved it".
  const before = await personal(page);
  const b = envelopes.getByRole("listitem", { name: "Want B" });
  await b.getByRole("button", { name: "Edit want Want B" }).click();
  const sheet = page.getByRole("dialog", { name: "Want B" });
  await sheet.getByRole("button", { name: "Take back from Want B" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await sheet.getByRole("textbox", { name: "How much" }).fill("1,000");
  await expect(sheet.getByText(/^Take ₹1,000 from Want B\? Want B is /)).toBeVisible();
  await expect(sheet.getByText("Move ₹1,000 from Kotak to HDFC")).toBeVisible();
  await sheet.getByRole("button", { name: "Take it back to spend" }).click();
  await expect(sheet).toHaveCount(0);
  // Depending on the day, the affordability step can also have a smaller pending take-back from B.
  // Track exactly the transfer we requested, including after its label changes to Moved.
  const row = page.getByRole("listitem", { name: "Take back from Want B" }).filter({hasText: /(?:Move|Moved) ₹1,000 from Kotak to HDFC/});
  await expect(row.getByText("Move ₹1,000 from Kotak to HDFC")).toBeVisible();
  expect(await personal(page)).toBe(before);
  await row.getByRole("button", { name: "I moved it" }).click();
  await expect(row.getByText(/^Moved ₹1,000 from Kotak to HDFC on /)).toBeVisible();
  await expect.poll(() => personal(page)).toBe(before + 100_000);
  await expect(page.getByRole("list", { name: "This month's wants" }).getByText("Back from envelopes")).toBeVisible();
});
