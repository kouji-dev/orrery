import { expect, Page, test } from "@playwright/test";

/**
 * E2E for the merged Resources tab (gauges + A7.7 process tree under one
 * "Orrery App" root) + A0.7 emit telemetry surfaces in the dev console, and
 * the agents-only status-bar readout.
 *
 * Backend-free: `process_tree` / `telemetry_emits` invokes reject in the
 * browser build, so the specs assert the panel chrome (tabs, privacy footer,
 * empty states) rather than live data — the data path is covered by the Rust
 * unit tests and the mergeRoots vitest specs.
 */

async function ready(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
}

test("the status-bar Dev chip opens the panel with the merged tab set (no Processes tab)", async ({ page }) => {
  await ready(page);
  await page.locator("app-status-bar .sb-dev").click();
  const panel = page.locator(".dvcon");
  await expect(panel).toBeVisible();

  for (const label of ["Perf", "Agents", "Projects", "Resources", "Emits"]) {
    await expect(panel.locator(".dvc-tab", { hasText: label })).toBeVisible();
  }
  await expect(panel.locator(".dvc-tab", { hasText: "Processes" })).toHaveCount(0);
});

test("Resources tab activates without a backend (empty tree state, no crash)", async ({ page }) => {
  await ready(page);
  await page.locator("app-status-bar .sb-dev").click();
  const tab = page.locator(".dvc-tab", { hasText: "Resources" });
  await tab.click();
  // the dev-console tabs are an .o-seg radiogroup (T08): the active one is aria-checked
  await expect(tab).toHaveAttribute("aria-checked", "true");
  await expect(page.locator(".dvcon")).toBeVisible(); // still alive after the failed poll
  await expect(page.locator(".dvcon")).toContainText("No process tree yet");
});

test("Emits tab carries the telemetry privacy contract in its footer", async ({ page }) => {
  await ready(page);
  await page.locator("app-status-bar .sb-dev").click();
  await page.locator(".dvc-tab", { hasText: "Emits" }).click();
  // A0.7 non-negotiable, stated in the UI itself
  await expect(page.locator(".dvcon")).toContainText(
    "names · keys · byte counts only — payload contents are never written",
  );
});

test("status bar readout is T00's Orrery · agents · CPU, and it deep-links to Resources", async ({ page }) => {
  await ready(page);
  const mem = page.locator("app-status-bar .sb-mem");
  await expect(mem).toBeVisible();
  await expect(mem).toHaveAttribute("title", /^Orrery .* · agents .* · CPU .*% — open the process tree$/);
  await expect(mem).toContainText("%");
  await mem.click();
  await expect(page.locator(".dvc-tab", { hasText: "Resources" })).toHaveAttribute("aria-checked", "true");
});
