import { defineConfig } from "@playwright/test";

// Browser tests of the rebuilt app (next/), against a throw-away server (see serve.sh).
// Run from the repo root: bun run next:e2e.
export const BASE_URL = "http://127.0.0.1:3124";

export default defineConfig({
  testDir: ".",
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: [["list"]],
  use: {
    baseURL: BASE_URL,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  webServer: {
    command: "bash serve.sh",
    url: `${BASE_URL}/healthz`,
    timeout: 240_000,
    reuseExistingServer: !process.env.CI,
  },
  outputDir: ".tmp/results",
});
