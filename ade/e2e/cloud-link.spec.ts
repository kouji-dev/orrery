import { expect, Page, test } from "@playwright/test";

/**
 * E2E for the ADE's Cloud connection and "Use this computer" (platform plan 14 steps 2 and 6),
 * against the dev server. Cloud is the scripted one (`FixtureHarnessBackend`,
 * src/app/harness-chat/fixture-backend.ts): `window.__ORRERY_HARNESS_FIXTURE__` set before boot;
 * `window.__ORRERY_HARNESS__` plays Cloud's event stream (`emitCloud`, `dropCloud`).
 */

interface FixtureHandle {
  joins: number;
  cloudStreamsOpen: number;
  dropCloud(error?: string | null): void;
  emitCloud(event: string, data?: unknown, id?: string): void;
}

async function boot(page: Page, cloud: Record<string, unknown>): Promise<void> {
  await page.addInitScript((c) => {
    (window as unknown as { __ORRERY_HARNESS_FIXTURE__: unknown }).__ORRERY_HARNESS_FIXTURE__ = { sessions: [], cloud: c };
  }, cloud);
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
}

const fixture = (page: Page, read: (f: FixtureHandle) => unknown) =>
  page.evaluate((src) => new Function("f", `return (${src})(f)`)((window as unknown as { __ORRERY_HARNESS__: FixtureHandle }).__ORRERY_HARNESS__), read.toString());

test("the status bar shows the Cloud link, and it reconnects on its own after a drop", async ({ page }) => {
  await boot(page, { signedIn: true, joined: true, events: true, interval: 0 });
  const item = page.getByTestId("sb-cloud");
  await expect(item).toHaveAttribute("data-state", "connected");
  await expect(item).toHaveText(/^\s*Cloud\s*$/);

  await fixture(page, (f) => f.dropCloud());
  await expect(item).toHaveAttribute("data-state", "unreachable");
  await expect(item).toContainText(/Cloud unreachable · retry/);
  // the first retry is 1 s out: back without a click
  await expect(item).toHaveAttribute("data-state", "connected", { timeout: 5_000 });
  expect(await fixture(page, (f) => f.cloudStreamsOpen)).toBe(1);

  // click → Settings → Orrery Cloud, which says the same
  await item.click();
  await expect(page.getByTestId("set-cloud-link")).toHaveAttribute("data-state", "connected");
});

test("a refused token says sign in again", async ({ page }) => {
  await boot(page, { signedIn: true, joined: true, events: true, unauthorized: true });
  await expect(page.getByTestId("sb-cloud")).toHaveAttribute("data-state", "sign_in_again");
  await expect(page.getByTestId("sb-cloud")).toContainText("Cloud: sign in again");
});

test("after the sign-in the ADE asks once to use this computer, and a yes joins it", async ({ page }) => {
  await boot(page, { signedIn: false, events: true, interval: 0, approveAfter: 0 });
  const item = page.getByTestId("sb-cloud");
  await expect(item).toHaveAttribute("data-state", "signed_out");
  await item.click();

  await page.getByTestId("cloud-relay").locator("input").fill("https://relay.fixture");
  await page.getByTestId("cloud-sign-in-start").click();
  await expect(page.getByTestId("cloud-signed-in")).toBeVisible();

  const prompt = page.getByTestId("cloud-join-prompt");
  await expect(prompt).toContainText("Use this computer as a machine in Cloud");
  await prompt.getByTestId("cloud-join-yes").click();
  await expect(prompt).toHaveCount(0);
  await expect.poll(() => fixture(page, (f) => f.joins)).toBe(1);
  await expect(page.getByTestId("set-cloud-join").locator("button, [role=switch]").first()).toHaveAttribute("aria-pressed", "true");
  await expect(item).toHaveAttribute("data-state", "connected");
});

test("Not now is remembered: no prompt, no join", async ({ page }) => {
  await boot(page, { signedIn: true, events: true });
  const prompt = page.locator("app-cloud-join-prompt").getByTestId("cloud-join-prompt");
  await expect(prompt).toBeVisible();
  await prompt.getByTestId("cloud-join-no").click();
  await expect(prompt).toHaveCount(0);
  expect(await fixture(page, (f) => f.joins)).toBe(0);
});

test("a dev build joins without asking", async ({ page }) => {
  await boot(page, { signedIn: true, devBuild: true, events: true });
  await expect.poll(() => fixture(page, (f) => f.joins)).toBe(1);
  await expect(page.getByTestId("cloud-join-prompt")).toHaveCount(0);
});
