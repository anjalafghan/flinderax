import { type Locator, type Page } from "@playwright/test";
import { expect } from "./fixtures";

export const PASSWORD = "correct horse battery";
export const SIGNUP_CODE = "e2e-code";

let counter = Date.now() % 100000;
// Workers run side by side and may start in the same millisecond: the worker's index keeps their
// names apart (two digits, so worker 1's name 23 is never worker 12's name 3).
const worker = String(Number(process.env.TEST_WORKER_INDEX ?? 0) % 100).padStart(2, "0");
/** A username nobody has used on this throw-away server. */
export const uniqueName = (prefix: string) => `${prefix}${worker}${counter++}`;

/** Creates an account through "Create an account"; registering signs you straight in. */
export async function register(page: Page, name: string) {
  await page.goto("/auth");
  await page.getByRole("button", { name: "Create an account", exact: true }).click();
  await page.locator("#reg-username").fill(name);
  await page.locator("#reg-code").fill(SIGNUP_CODE);
  await page.locator("#reg-password").fill(PASSWORD);
  const [res] = await Promise.all([
    page.waitForResponse((r) => r.url().includes("/api/common/register")),
    page.locator("form:visible button[type=submit]").click(),
  ]);
  expect(res.status(), await res.text()).toBe(200);
  await expect(page).not.toHaveURL(/\/auth/);
}

export async function signIn(page: Page, name: string) {
  // The sign-in form is the one /auth opens on.
  await page.goto("/auth");
  await page.locator("#username").fill(name);
  await page.locator("#password").fill(PASSWORD);
  await page.locator("form:visible button[type=submit]").click();
  await expect(page).not.toHaveURL(/\/auth/);
}

/** Signs out from Me, the way a person does. */
export async function signOut(page: Page) {
  await page.goto("/me/settings");
  await page.getByRole("button", { name: "Sign out", exact: true }).click();
  await expect(page).toHaveURL(/\/auth/);
}

/** Starts a jar for this signed-in user (no starter slips). */
export async function startJar(page: Page) {
  await page.goto("/joy");
  await page.getByRole("button", { name: /Start our jar/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();
}

/** Writes one slip into the jar. */
export async function writeSlip(page: Page, title: string, cost = "0") {
  await page.goto("/joy/slips/new");
  await page.getByRole("textbox", { name: "The idea" }).fill(title);
  await page.getByRole("spinbutton", { name: "Cost for both of us" }).fill(cost);
  await page.locator("#save-btn").click();
  await expect(page).toHaveURL(/\/joy\/slips$/);
}

/**
 * "To review" asks one thing at a time: puts the others off until `ask` is the one on show. Its kinds
 * are read by separate requests and a later answer can take the front, so wait until all have landed.
 */
export async function reviewUntil(page: Page, ask: Locator) {
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("heading", { name: "To review" })).toBeVisible();
  for (let i = 0; i < 12 && !(await ask.isVisible()); i++) await page.getByRole("button", { name: "Later, show the next one" }).click();
  await expect(ask).toBeVisible();
}

/**
 * Breaks an envelope's seal. It drops in from above the screen first, so wait for it to land, as a
 * person does. The seal then breathes for ever and is never "stable" for a click: hence `force`.
 */
export async function openEnvelope(page: Page) {
  await expect(page.locator("#env")).toBeVisible();
  await page.locator("#env").evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
  await page.getByRole("button", { name: "Open the envelope" }).click({ force: true });
}
