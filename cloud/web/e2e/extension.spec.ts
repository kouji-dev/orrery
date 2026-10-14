import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("toggle an extension → the config.toml diff → save to the machine", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/extensions?machine=m-cloud1");

  const pending = page.getByRole("complementary", { name: "Pending change" });
  await expect(pending).toContainText("No unsaved changes");
  // The rows are what the node reported, with its versions.
  await expect(page.locator(".ext-row", { hasText: "web-search" })).toContainText("0.3.1");

  await page.getByRole("button", { name: "Toggle web-search" }).click();
  await expect(page.locator(".ext-row.changed")).toContainText("[extensions.web-search] enabled = true");
  await expect(pending).toContainText("1 change to save");
  // orr-diff (decision 0010): sign column + the TOML, syntax-highlighted on --well
  await expect(pending.locator(".o-diff__line")).toHaveText([" [extensions.web-search]", "−enabled = false", "+enabled = true"]);

  await pending.getByRole("button", { name: "Save to cloud-orrery-1" }).click();
  await expect(pending).toContainText("No unsaved changes");
  // One batch (all or nothing), with the CSRF token the server asks for.
  expect(st.writes).toContainEqual({ method: "PUT", path: "/machines/m-cloud1/config", body: { keys: [{ key: "extensions.web-search.enabled", value: true }] } });
  expect(st.csrfRefused).toBe(0);
  expect(st.machineLayers["m-cloud1"]!.find((k) => k.key === "extensions.web-search.enabled")?.value).toBe(true);
  await expect(page.locator(".cw-toast", { hasText: "config.toml updated on cloud-orrery-1" })).toBeVisible();

  // Discard puts the toggles back.
  await page.getByRole("button", { name: "Toggle git" }).click();
  await expect(pending).toContainText("1 change to save");
  await pending.getByRole("button", { name: "Discard" }).click();
  await expect(pending).toContainText("No unsaved changes");
});

test("Install from a source copies the install command (the node installs; no remote path)", async ({ page }) => {
  await mockCloud(page);
  await page.goto("/extensions?machine=m-cloud1");
  const btn = page.getByRole("button", { name: "Install from a source" });
  await expect(btn).toBeVisible();
  await btn.click();
  await expect(page.locator(".cw-toast", { hasText: "orrery install <source>" })).toBeVisible();
});

test("Agent defaults: provider + model join the pending change and save as config.toml keys", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/extensions?machine=m-cloud1&tab=agents");
  const pending = page.getByRole("complementary", { name: "Pending change" });
  const group = page.getByRole("group", { name: "Agent defaults" });
  await expect(group).toContainText("providers.default");
  await expect(group).toContainText("Reasoning effort");
  await expect(pending).toContainText("No unsaved changes");

  await group.getByRole("button", { name: "anthropic" }).click();
  await page.getByRole("option", { name: "openai" }).click();
  await group.getByLabel("Default model").fill("gpt-5.1");
  await expect(pending).toContainText("2 changes to save");
  await expect(pending.locator(".o-diff__line")).toContainText(["[providers]", '+default = "openai"', "[providers.openai]", '+model = "gpt-5.1"']);

  await pending.getByRole("button", { name: "Save to cloud-orrery-1" }).click();
  await expect(pending).toContainText("No unsaved changes");
  expect(st.writes).toContainEqual({
    method: "PUT",
    path: "/machines/m-cloud1/config",
    body: { keys: [{ key: "providers.default", value: "openai" }, { key: "providers.openai.model", value: "gpt-5.1" }] },
  });
});
