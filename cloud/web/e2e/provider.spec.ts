import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("configure a provider in Orrery Cloud → masked and synced", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/extensions?machine=m-cloud1&tab=providers");

  const openai = page.locator('[data-provider="openai"]');
  await expect(openai).toContainText("not configured");
  await expect(openai).toContainText('[providers.openai] apiKey = "$OPENAI_API_KEY"');

  await openai.getByRole("button", { name: "Configure" }).click();
  const key = openai.locator("#pk-openai input, input#pk-openai").first();
  await key.fill("sk-test-abcd1234");
  await expect(key).toHaveAttribute("type", "password");
  await openai.getByRole("button", { name: /Save in Orrery Cloud · sync to every machine/ }).click();
  await expect(page.locator(".cw-toast", { hasText: "Saved · openai is the default · synced to narut-desktop · cloud-orrery-1" })).toBeVisible();

  // The secret and the default model in one batch to the user layer.
  expect(st.writes).toContainEqual({
    method: "PUT",
    path: "/config",
    body: { keys: [{ key: "providers.openai.apiKey", value: "sk-test-abcd1234", secret: true }, { key: "providers.openai.model", value: "gpt-5.1" }, { key: "providers.default", value: "openai" }] },
  });

  await expect(openai).toContainText("set in Orrery Cloud · synced to 2 machines");
  await expect(openai).toContainText("[providers.openai] apiKey = ••••1234");
  await expect(openai).not.toContainText("sk-test-abcd1234");

  // Remove deletes every key of the table from that layer.
  // The agent defaults name it now.
  await page.goto("/extensions?machine=m-cloud1&tab=agents");
  await expect(page.locator('kj-select[aria-label="Default provider"]').getByRole("button")).toHaveText(/openai/);
  await page.goto("/extensions?machine=m-cloud1&tab=providers");
  await openai.getByRole("button", { name: "Remove" }).click();
  await expect(openai).toContainText("not configured");
  expect(st.user.some((k) => k.key.startsWith("providers.openai."))).toBe(false);
  expect(st.writes.at(-1)).toEqual({ method: "PUT", path: "/config", body: { keys: [], delete: ["providers.openai.apiKey", "providers.openai.model", "providers.default"] } });
});

test("no default provider: the agent defaults say \"not set\", not the first provider", async ({ page }) => {
  await mockCloud(page);
  await page.goto("/extensions?machine=m-cloud1&tab=agents");
  const pick = page.locator('kj-select[aria-label="Default provider"]').getByRole("button");
  await expect(pick).toHaveText(/not set/);
  await expect(pick).not.toHaveText(/anthropic/);
  await expect(page.locator(".def-unset")).toContainText("No default provider");
});
