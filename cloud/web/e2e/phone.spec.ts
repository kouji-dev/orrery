import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

test("phone: boot → Home → a waiting session → consent bottom sheet → answered", async ({ page }) => {
  await mockCloud(page, { scenario: "consent-prompt", stopAfter: "orrery.consent.request" });
  // The boot screen shows for ~1.2 s from the first render, shorter than a locator's polling once the
  // page is slow to load: the page itself notes the "Skip" button when it appears.
  await page.addInitScript(() => {
    const seen = () => document.querySelector('button.boot[aria-label="Skip"]') && ((window as unknown as { bootSeen: boolean }).bootSeen = true);
    new MutationObserver(seen).observe(document, { childList: true, subtree: true });
  });
  await page.goto("/");

  // The boot screen, then the phone's Home (sessions) with its tab bar.
  await expect.poll(() => page.evaluate(() => (window as unknown as { bootSeen?: boolean }).bootSeen === true), { timeout: 15_000 }).toBe(true);
  await expect(page).toHaveURL(/\/sessions$/);
  await expect(page.getByRole("heading", { name: "Sessions" })).toBeVisible({ timeout: 10_000 });
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
  await expect(page.locator(".needs-card")).toContainText("api-refactor on cloud-orrery-1");

  await page.locator(".needs-card").click();
  await expect(page).toHaveURL(/\/sessions\/m-cloud1\/api-refactor/);
  await expect(page.getByRole("heading", { name: "api-refactor" })).toBeVisible();

  // The consent arrives on the stream; on a phone it opens as a bottom sheet.
  const sheet = page.locator("cw-consent-sheet");
  await expect(sheet).toBeVisible({ timeout: 10_000 });
  await expect(sheet).toContainText("Run a command?");
  await sheet.getByRole("button", { name: "Allow once" }).click();
  await expect(sheet).toBeHidden();

  // Back to Home; Machines and Settings are tabs.
  await page.getByRole("link", { name: "Back" }).click();
  await page.getByRole("navigation", { name: "Sections" }).getByRole("link", { name: "Machines" }).click();
  await expect(page.locator(".m-row")).toHaveCount(3);
  await page.getByRole("navigation", { name: "Sections" }).getByRole("link", { name: "Settings" }).click();
  await expect(page.getByText("Notify me when")).toBeVisible();
});

test("PWA: manifest and service worker are served", async ({ request }) => {
  const manifest = await request.get("/manifest.webmanifest");
  expect(manifest.ok()).toBe(true);
  const m = (await manifest.json()) as { display: string; start_url: string; icons: { purpose?: string }[] };
  expect(m.display).toBe("standalone");
  expect(m.start_url).toBe("/sessions");
  expect(m.icons.some((i) => i.purpose === "maskable")).toBe(true);
  const sw = await request.get("/sw.js");
  expect(sw.ok()).toBe(true);
  expect(await sw.text()).toContain('pathname.startsWith("/api/")');
});
