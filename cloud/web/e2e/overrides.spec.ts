import { expect, test } from "@playwright/test";

import { defaultState, mockCloud } from "./mock-api";

/**
 * Platform plan 10, found live: a key a machine's own config.toml keeps over the one
 * Orrery Cloud delivers (platform decision 0007 §4) is said where the key is set and on the
 * machine's page, from what its node's heartbeat names (key names only).
 */
test("a key a machine overrides locally is said where it is set and on the machine", async ({ page }) => {
  const machines = defaultState().machines.map((m) => (m["id"] === "m-desk" ? { ...m, overrides: ["providers.default", "providers.openai.model"] } : m));
  await mockCloud(page, { machines });

  await page.goto("/extensions?machine=m-desk&tab=agents");
  const defaults = page.locator(".agent-defaults .override-note");
  await expect(defaults).toHaveCount(1);
  await expect(defaults).toHaveText("narut-desktop overrides providers.default locally — remove it there, or orrery config unset providers.default");

  await page.goto("/extensions?machine=m-desk&tab=providers");
  const openai = page.locator('[data-provider="openai"] .override-note');
  await expect(openai).toContainText("narut-desktop overrides providers.openai.model locally");
  await expect(openai).toContainText("orrery config unset providers.openai.model");
  await expect(page.locator('[data-provider="anthropic"] .override-note')).toHaveCount(0);

  // Another machine's layer: nothing of narut-desktop's.
  await page.goto("/extensions?machine=m-cloud1&tab=agents");
  await expect(page.locator(".agent-defaults")).toBeVisible();
  await expect(page.locator(".override-note")).toHaveCount(0);

  await page.goto("/machines/m-desk");
  const detail = page.getByRole("complementary", { name: "Machine details" });
  await expect(detail.locator(".override-note")).toHaveCount(2);
  await expect(detail).toContainText("Its own config.toml wins");
  await expect(detail).toContainText("narut-desktop overrides providers.default locally");

  await page.goto("/machines/m-cloud1");
  await expect(page.getByRole("complementary", { name: "Machine details" })).toBeVisible();
  await expect(page.locator(".override-note")).toHaveCount(0);
});
