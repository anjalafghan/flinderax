import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// Money › Transactions: a cash payment typed by hand shows on top, re-filed as Dates it is locked and
// found under the Dates filter, and deleting it puts the wallet back where it was. Synthetic payee,
// round amounts.

test("a hand-typed cash payment: added, re-filed as Dates, deleted", async ({ page }) => {
  await register(page, uniqueName("txns"));
  const made = await page.request.post("/api/account/create", {
    data: { name: "Wallet", kind: "cash", balance: "1,000" },
    headers: { "X-Joy": "1" },
  });
  expect(made.ok(), await made.text()).toBe(true);
  const { account_id } = (await made.json()) as { account_id: string };
  const wallet = async () => {
    const accounts = (await (await page.request.get("/api/accounts")).json()) as { account_id: string; balance_paise: number }[];
    return accounts.find((a) => a.account_id === account_id)!.balance_paise;
  };
  expect(await wallet()).toBe(100_000);

  await page.goto("/money");
  await page.getByRole("navigation", { name: "Money pages" }).getByRole("link", { name: "Spending" }).click();
  await expect(page).toHaveURL(/\/money\/transactions$/);
  await expect(page.getByRole("heading", { name: "Spending", level: 1 })).toBeVisible();

  await page.getByRole("button", { name: "Add a transaction" }).click();
  const form = page.getByRole("form", { name: "Add a transaction" });
  await expect(form.getByLabel("Account or card")).toHaveValue(`account:${account_id}`);
  await form.getByLabel("Amount (₹)").fill("120");
  await form.getByLabel("Payee").fill("Tea stall");
  await form.getByLabel("Category").selectOption("food");
  await form.getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Added." })).toBeVisible();

  // The month's list (the breakdown above it names payees too).
  const list = page.getByRole("list", { name: "Transactions" });
  const tea = list.getByRole("listitem", { name: "Tea stall" });
  await expect(list.getByRole("listitem").first()).toHaveAttribute("aria-label", "Tea stall");
  // The whole row is one button: it opens the payment's form in a sheet.
  const cell = tea.getByRole("button", { name: /^Tea stall,/ });
  const sheet = page.getByRole("dialog");
  const close = () => sheet.getByRole("button", { name: "Close" }).click();
  await cell.click();
  await expect(sheet.getByText("By hand")).toBeVisible();
  await expect(sheet.getByText("−₹120")).toBeVisible();
  await expect(sheet.getByRole("img", { name: "Category fixed by hand" })).toBeVisible();
  await close();
  await expect.poll(wallet).toBe(88_000);

  await page.getByRole("button", { name: "Uncategorised" }).click();
  await expect(tea).toHaveCount(0);
  await expect(page.getByText("Nothing uncategorised this month.")).toBeVisible();

  await page.getByRole("button", { name: "All" }).click();
  await cell.click();
  await sheet.getByRole("combobox", { name: "Category" }).selectOption("dates");
  await sheet.getByRole("button", { name: "Save", exact: true }).click();
  await expect(sheet).toHaveCount(0);
  await page.getByRole("button", { name: "Dates", exact: true }).click();
  await expect(cell).toHaveAccessibleName("Tea stall, ₹120, Dates");
  // The re-file reached the server: a reload still files it as Dates.
  await page.reload();
  await page.getByRole("button", { name: "Dates", exact: true }).click();
  await expect(cell).toHaveAccessibleName("Tea stall, ₹120, Dates");
  await cell.click();

  await sheet.getByRole("button", { name: "Delete" }).click();
  await sheet.getByRole("button", { name: "Delete? Its balance change goes too" }).click();
  await expect(sheet).toHaveCount(0);
  await expect(tea).toHaveCount(0);
  await expect.poll(wallet).toBe(100_000);
});
