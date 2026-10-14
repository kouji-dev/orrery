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
