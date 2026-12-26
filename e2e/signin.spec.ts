import { expect, test } from "./fixtures";
import { register, signIn, signOut, uniqueName } from "./helpers";

test("sign up, sign out, sign in: the nav shows Today, Money, Us and Me", async ({ page }) => {
  const name = uniqueName("signin");
  await register(page, name);
  await signOut(page);

  // Signed out, the app sends you to sign in.
  await page.goto("/money");
  await expect(page).toHaveURL(/\/auth/);

  await signIn(page, name);
  const nav = page.getByRole("navigation", { name: "Main" });
  for (const place of ["Today", "Money", "Us", "Me"]) {
    await expect(nav.getByRole("link", { name: place, exact: true })).toBeVisible();
  }
  // The session survives a reload (the HttpOnly cookie, not a token in the page).
  await page.reload();
  await expect(nav.getByRole("link", { name: "Me", exact: true })).toBeVisible();
});

test("the service worker registers", async ({ page }) => {
  await page.goto("/auth");
  const scope = await page.evaluate(async () => {
    const reg = await Promise.race([
      navigator.serviceWorker.ready,
      new Promise<never>((_, no) => setTimeout(() => no(new Error("service worker not ready in 10s")), 10_000)),
    ]);
    return reg.scope;
  });
  expect(new URL(scope).pathname).toBe("/");
});
