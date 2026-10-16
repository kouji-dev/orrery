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
  // Said as the node does it (harness decision 0052): an extension loads when its node restarts.
  await expect(pending).toContainText("an extension turned on or off takes effect when cloud-orrery-1's node restarts");
  await expect(pending).not.toContainText("next turn");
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

test("Agent defaults: provider + model join the pending change and save as config.toml keys", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/extensions?machine=m-cloud1&tab=agents");
  const pending = page.getByRole("complementary", { name: "Pending change" });
  const group = page.getByRole("group", { name: "Agent defaults" });
  await expect(group).toContainText("providers.default");
  // Unset: said so, with no model or reasoning row for a provider nobody picked.
  await expect(group).toContainText("No default provider");
  await expect(group).not.toContainText("Reasoning effort");
  await expect(pending).toContainText("No unsaved changes");

  await group.getByRole("button", { name: "not set" }).click();
  await page.getByRole("option", { name: "openai" }).click();
  await group.getByLabel("Default model").fill("gpt-5.1");
  await expect(group).toContainText("providers.openai.reasoning");
  await group.getByRole("button", { name: "default" }).click();
  await page.getByRole("option", { name: "high" }).click();
  await expect(pending).toContainText("3 changes to save");
  await expect(pending).toContainText("a default reaches the next new session");
  await expect(pending.locator(".o-diff__line")).toContainText([
    "[providers]",
    '+default = "openai"',
    "[providers.openai]",
    '+model = "gpt-5.1"',
    "[providers.openai]",
    '+reasoning = "high"',
  ]);

  await pending.getByRole("button", { name: "Save to cloud-orrery-1" }).click();
  await expect(pending).toContainText("No unsaved changes");
  expect(st.writes).toContainEqual({
    method: "PUT",
    path: "/machines/m-cloud1/config",
    body: {
      keys: [
        { key: "providers.default", value: "openai" },
        { key: "providers.openai.model", value: "gpt-5.1" },
        { key: "providers.openai.reasoning", value: "high" },
      ],
    },
  });
});
