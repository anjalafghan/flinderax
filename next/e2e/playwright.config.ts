import { defineConfig } from "@playwright/test";

// Browser tests of the rebuilt app (next/), against a throw-away server (see serve.sh).
// Run from the repo root: bun run next:e2e.
// NEXT_E2E_PORT moves it, so worktrees can run their suites side by side.
export const BASE_URL = `http://127.0.0.1:${process.env.NEXT_E2E_PORT ?? "3124"}`;

const WORKERS = process.env.NEXT_E2E_WORKERS;

export default defineConfig({
  testDir: ".",
  timeout: 30_000,
  // Every test signs up its own people from its own addresses (fixtures.ts, helpers.ts), so tests
  // run side by side on the one server: half the cores by default (6 on the 12-core Mac: 118s -> 30s;
  // 8 passed too). NEXT_E2E_WORKERS sets it (a number or "50%"); 1 runs them one at a time.
  fullyParallel: true,
  workers: WORKERS ? (WORKERS.endsWith("%") ? WORKERS : Number(WORKERS)) : "50%",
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
