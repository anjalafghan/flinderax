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
  // The category is the row's one control: it opens the rest.
  const cell = tea.getByRole("button", { name: /^Category for Tea stall/ });
  await cell.click();
  await expect(tea.getByText("By hand")).toBeVisible();
  await expect(tea.getByText("−₹120")).toBeVisible();
  await expect(tea.getByRole("img", { name: "Category fixed by hand" })).toBeVisible();
  await expect.poll(wallet).toBe(88_000);

  await page.getByRole("button", { name: "Uncategorised" }).click();
  await expect(tea).toHaveCount(0);
  await expect(page.getByText("Nothing uncategorised this month.")).toBeVisible();

  await page.getByRole("button", { name: "All" }).click();
  await cell.click();
  await tea.getByRole("combobox", { name: "Category for Tea stall" }).selectOption("dates");
  await page.getByRole("button", { name: "Dates", exact: true }).click();
  await expect(tea.getByRole("button", { name: "Category for Tea stall: Dates" })).toBeVisible();
  await cell.click();
  await expect(tea.getByRole("img", { name: "Category fixed by hand" })).toBeVisible();
  // The re-file reached the server: a reload still files it as Dates.
  await page.reload();
  await page.getByRole("button", { name: "Dates", exact: true }).click();
  await expect(tea.getByRole("button", { name: "Category for Tea stall: Dates" })).toBeVisible();
  await cell.click();

  await tea.getByRole("button", { name: "Delete" }).click();
  await expect(tea.getByText("Delete this transaction? Its balance change goes too.")).toBeVisible();
  await tea.getByRole("button", { name: "Yes, delete" }).click();
  await expect(tea).toHaveCount(0);
  await expect.poll(wallet).toBe(100_000);
});
