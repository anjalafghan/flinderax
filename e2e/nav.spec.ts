import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";

// Navigation: the four places and every tab under them open with a heading and no console error;
// an old /money#account-x link lands on Accounts. Checked on a phone and on a desktop.

const PLACES: { place: string; path: string; tabs: [label: string, path: string][] }[] = [
  {
    place: "Money",
    path: "/money",
    tabs: [
      ["Overview", "/money"],
      ["Spending", "/money/transactions"],
      ["Cards", "/money/cards"],
      ["Accounts", "/money/accounts"],
      ["Budget", "/money/budget"],
    ],
  },
  { place: "Us", path: "/people", tabs: [["People", "/people"]] },
  {
    place: "Me",
    path: "/me",
    tabs: [
      ["Habits", "/me"],
      ["This week", "/me/week"],
      ["Month review", "/me/review"],
      ["Treats", "/me/treats"],
      ["Health", "/me/health"],
      ["Settings", "/me/settings"],
    ],
  },
];

for (const [name, viewport] of [
  ["375 px", { width: 375, height: 800 }],
  ["1280 px", { width: 1280, height: 900 }],
] as const) {
  test.describe(`at ${name}`, () => {
    test.use({ viewport });

    test("every tab of every place opens with its heading and no console error", async ({ page }) => {
      const errors: string[] = [];
      page.on("pageerror", (e) => errors.push(e.message));
      page.on("console", (m) => {
        if (m.type() === "error" && !m.text().includes("Failed to load resource")) errors.push(m.text());
      });
      await register(page, uniqueName("nav"));

      for (const { place, path, tabs } of PLACES) {
        await page.goto(path);
        const pages = page.getByRole("navigation", { name: `${place} pages` });
        for (const [label, to] of tabs) {
          await pages.getByRole("link", { name: label, exact: true }).click();
          await expect(page).toHaveURL(new RegExp(`${to}$`));
          await expect(page.locator("main h1").first(), `${place} / ${label}`).toBeVisible();
          await expect(pages.getByRole("link", { name: label, exact: true })).toHaveAttribute("aria-current", "page");
        }
      }
      expect(errors).toEqual([]);
    });

    test("an old /money#account link lands on Accounts", async ({ page }) => {
      await register(page, uniqueName("navhash"));
      await page.goto("/money#account-x");
      await expect(page).toHaveURL(/\/money\/accounts#account-x$/);
      await expect(page.getByRole("heading", { name: "Accounts", level: 1 })).toBeVisible();
    });
  });
}
