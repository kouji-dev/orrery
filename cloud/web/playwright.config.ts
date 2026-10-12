import { defineConfig, devices } from "@playwright/test";

/**
 * E2E against the dev server with the API mocked by route interception
 * (e2e/mock-api.ts): no cloud/server, no relay, no network.
 */
const PORT = Number(process.env["CLOUD_WEB_E2E_PORT"] ?? 4311);

export default defineConfig({
  testDir: "e2e",
  testMatch: "**/*.spec.ts",
  timeout: 30_000,
  expect: { timeout: 8_000 },
  fullyParallel: true,
  workers: 2,
  reporter: [["list"]],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    viewport: { width: 1440, height: 908 },
    trace: "retain-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 1440, height: 908 } } }],
  webServer: {
    command: `pnpm exec ng serve --port ${PORT} --host 127.0.0.1`,
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: !process.env["CI"],
    timeout: 180_000,
  },
});
