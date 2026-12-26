import { expect, test } from "./fixtures";
import { register, uniqueName } from "./helpers";
import { BASE_URL } from "./playwright.config";

// Me: a Claude connector token is made, read once, opens /api/token-info with the chosen scopes,
// is revoked, and then opens nothing; the bank-texts key is shown once after a confirm.

test("a connector token is shown once, works with its scopes, and stops when revoked", async ({ page, context }) => {
  await register(page, uniqueName("me"));
  await page.goto("/me/settings");
  await page.getByRole("button", { name: /^Claude connector/ }).click();
  await expect(page.getByText(`Connector address: ${BASE_URL}/mcp`, { exact: true })).toBeVisible();

  await page.getByLabel("Name").fill("E2E laptop");
  await page.getByRole("checkbox", { name: "Change Dates" }).uncheck();
  const [res] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/tokens") && r.request().method() === "POST"),
    page.getByRole("button", { name: "Make a token" }).click(),
  ]);
  expect(res.status()).toBe(201);
  expect(res.request().headers()["idempotency-key"]).toBeTruthy();

  await expect(page.getByText("Copy this token now: it is shown only once.")).toBeVisible();
  const token = (await page.locator("code", { hasText: /^joy_/ }).textContent())!.trim();
  expect(token).toMatch(/^joy_.{48}$/);
  // Never in a URL or in storage.
  expect(page.url()).not.toContain(token);
  const stored = await page.evaluate(() => JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage }));
  expect(stored).not.toContain(token);

  // The token opens token-info with the scopes chosen, and no session cookie is needed.
  const bearer = { Authorization: `Bearer ${token}` };
  const info = await page.request.get("/api/token-info", { headers: bearer });
  expect(info.status()).toBe(200);
  expect((await info.json()).scopes).toEqual(["money:read", "dates:read"]);

  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByText(/^E2E laptop · Read money, Read Dates · /)).toBeVisible();
  await expect(page.getByText(token)).toHaveCount(0);
  // After a reload the list says when the token was used, and still never shows it.
  await page.reload();
  await page.getByRole("button", { name: /^Claude connector/ }).click();
  await expect(page.getByText("E2E laptop · Read money, Read Dates · last used just now")).toBeVisible();
  expect(await page.content()).not.toContain(token);

  await page.getByRole("button", { name: "Revoke E2E laptop" }).click();
  const [revoked] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/revoke")),
    page.getByRole("button", { name: "Tap again to revoke E2E laptop" }).click(),
  ]);
  expect(revoked.status()).toBe(200);
  expect(revoked.request().headers()["idempotency-key"]).toBeTruthy();
  await expect(page.getByText(/^E2E laptop ·/)).toHaveCount(0);

  // A fresh request context without the session cookie: only the bearer speaks.
  const bare = await context.request.get("/api/token-info", { headers: bearer });
  expect(bare.status()).toBe(401);
});

test("the bank-texts key: a confirm, then shown once", async ({ page }) => {
  await register(page, uniqueName("mekey"));
  await page.goto("/me/settings");
  await page.getByRole("button", { name: /^Bank texts/ }).click();
  await expect(page.getByText("No text yet")).toBeVisible();

  // The first key: nothing stops working, so no confirm.
  await page.getByRole("button", { name: "Make a new key" }).click();
  const first = (await page.locator("code", { hasText: /^fx_/ }).textContent())!.trim();
  await page.getByRole("button", { name: "Done" }).click();

  // The shortcut's call works with it.
  const hook = await page.request.post("/api/hook/ingest", {
    headers: { "X-Ingest-Key": first },
    data: { text: "Rs.100.00 debited from A/c X9999 on 01Dec26 to CAFE EXAMPLE Refno 430500000001." },
  });
  expect(hook.status()).toBe(200);
  await page.reload();
  await page.getByRole("button", { name: /^Bank texts/ }).click();
  await expect(page.getByText("Last text just now")).toBeVisible();

  // A second key asks first, and the old one stops.
  await page.getByRole("button", { name: "Make a new key" }).click();
  await expect(page.getByText("The iPhone shortcut stops working until you paste the new key into it.")).toBeVisible();
  const [rotated] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/ingest/key/rotate")),
    page.getByRole("button", { name: "Yes, make a new key" }).click(),
  ]);
  expect(rotated.request().headers()["idempotency-key"]).toBeTruthy();
  await expect(page.getByText("Copy this key now: it is shown only once.")).toBeVisible();
  const second = (await page.locator("code", { hasText: /^fx_/ }).textContent())!.trim();
  expect(second).not.toBe(first);
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByText(second)).toHaveCount(0);

  const old = await page.request.post("/api/hook/ingest", { headers: { "X-Ingest-Key": first }, data: { text: "Rs.1.00 debited" } });
  expect(old.status()).toBe(401);
});
