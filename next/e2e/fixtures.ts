import { test as base, expect } from "@playwright/test";
import { BASE_URL } from "./playwright.config";

let n = 0;

/**
 * Every test gets its own browser context and its own client address. The server rate-limits
 * sign-ups per address, and a whole suite from one address would hit that. `partner` is a second
 * person in a context of their own (another address too), for tests that need two.
 */
export const test = base.extend<{ partner: import("@playwright/test").Page }>({
  context: async ({ browser }, use) => {
    n += 1;
    const context = await browser.newContext({
      baseURL: BASE_URL,
      extraHTTPHeaders: { "fly-client-ip": `10.78.${(n >> 8) & 255}.${n & 255}` },
    });
    await use(context);
    await context.close();
  },
  partner: async ({ browser }, use) => {
    n += 1;
    const context = await browser.newContext({
      baseURL: BASE_URL,
      extraHTTPHeaders: { "fly-client-ip": `10.79.${(n >> 8) & 255}.${n & 255}` },
    });
    await use(await context.newPage());
    await context.close();
  },
});

export { expect };
