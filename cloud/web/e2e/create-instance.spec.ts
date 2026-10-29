import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("create an instance → five provisioning steps → ready → open it", async ({ page }) => {
  const st = await mockCloud(page, { provisionPolls: 1 });
  await page.goto("/add");

  const card = page.getByRole("region", { name: "Create an instance" });
  await card.getByRole("radio", { name: /Medium/ }).click();
  await expect(card.locator(".breakdown")).toContainText("Hetzner cx32");
  await expect(card.locator(".breakdown")).toContainText("€14.09/mo");
  await expect(page.locator("#i-name")).toHaveValue("cloud-orrery-2");

  await card.getByRole("button", { name: /Create cloud-orrery-2 · €14\.09\/mo/ }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/instances", body: { name: "cloud-orrery-2", size: "cx32", region: "fsn1" } });

  const steps = card.getByRole("list", { name: "Provisioning" }).locator("li");
  await expect(steps).toHaveCount(5);
  await expect(steps.nth(0)).toContainText("Create the VPS at Hetzner fsn1");
  await expect(steps.nth(4)).toHaveAttribute("data-state", "done", { timeout: 15_000 });
  await expect(page.locator(".cw-toast", { hasText: "cloud-orrery-2 is ready" })).toBeVisible();

  await card.getByRole("button", { name: "Open cloud-orrery-2" }).click();
  await expect(page).toHaveURL(/\/machines\/m-cloud-orrery-2$/);
  await expect(page.getByRole("complementary", { name: "Machine details" })).toContainText("€14.09/mo");
});
