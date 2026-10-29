import { expect, Page, test } from "@playwright/test";

/**
 * Design orrery-v2 sb-dev-slot: the floating FAB rail is gone — Tweaks and the
 * Dev console launch from bordered pill chips in the status bar's right
 * cluster, and each panel pops up ABOVE the footer instead of floating over
 * the workspace content. Backend-free: chips and panels render without Tauri.
 */

async function ready(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForSelector("app-status-bar");
}

async function openTweaks(page: Page): Promise<void> {
  // Tweaks left the status bar (T00): it is a command now
  await page.keyboard.press("Control+Shift+P");
  await page.keyboard.type("Tweaks");
  await page.keyboard.press("Enter");
}

test("the FAB rail is gone; Dev is an outline pill in the status bar, Tweaks a command (T00)", async ({ page }) => {
  await ready(page);
  await expect(page.locator(".fab")).toHaveCount(0);
  await expect(page.locator("app-status-bar button", { hasText: "Tweaks" })).toHaveCount(0);
  const dev = page.locator("app-status-bar .sb-dev");
  await expect(dev).toBeVisible();
  // the chip reads as a control: bordered pill, not quiet footer text
  await expect(dev).toHaveCSS("border-radius", "999px");
});

test("the Tweaks command opens its panel; Esc dismisses it", async ({ page }) => {
  await ready(page);
  await openTweaks(page);
  await expect(page.locator(".tweak-panel")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator(".tweak-panel")).toHaveCount(0);
});

test("the Dev chip toggles the console, anchored above the status bar", async ({ page }) => {
  await ready(page);
  const chip = page.locator("app-status-bar .sb-dev");
  await chip.click();
  const panel = page.locator(".dvcon .o-dialog");
  await expect(panel).toBeVisible();
  // pops up from the footer: the panel's bottom edge sits above the status bar
  const [panelBox, footBox] = await Promise.all([
    panel.boundingBox(),
    page.locator("app-status-bar footer, app-status-bar > *").first().boundingBox(),
  ]);
  expect(panelBox!.y + panelBox!.height).toBeLessThanOrEqual(footBox!.y + 1);
  await chip.click();
  await expect(panel).toHaveCount(0);
});
