import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("settings: quiet hours saved as one batch of notify.* keys; prices in the display currency", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/settings");

  // Quiet hours: the toggle writes the switch, the window and this browser's offset in one batch.
  const notifications = page.getByRole("region", { name: "Notifications" });
  await notifications.getByRole("button", { name: "Quiet hours" }).click();
  await expect(page.locator(".cw-toast", { hasText: "notify.quiet = true saved" })).toBeVisible();
  const batch = st.writes.find((w) => w.path === "/config")?.body as { keys: { key: string; value: unknown }[] };
  expect(batch.keys.map((k) => k.key)).toEqual(["notify.quiet", "notify.quietStart", "notify.quietEnd", "notify.utcOffset"]);
  expect(batch.keys.slice(0, 3).map((k) => k.value)).toEqual([true, "22:00", "08:00"]);
  expect(typeof batch.keys[3]!.value).toBe("number");

  // Moving the window saves both ends together.
  await notifications.locator("#q-start").fill("23:30");
  await notifications.getByRole("button", { name: "Save hours" }).click();
  await expect(page.locator(".cw-toast", { hasText: "Quiet hours 23:30 – 08:00 saved" })).toBeVisible();

  // The relay address comes from /me.
  await expect(page.getByRole("region", { name: "Relay" })).toContainText("relay.orrery.test");

  // Display currency: PATCH /me, then every price is the server's converted figure.
  await page.getByLabel("Display currency").getByRole("button").click();
  await page.getByRole("option", { name: "USD" }).click();
  await expect(page.locator(".cw-toast", { hasText: "Prices shown in USD" })).toBeVisible();
  expect(st.writes).toContainEqual({ method: "PATCH", path: "/me", body: { display_currency: "USD" } });
  await expect(page.getByRole("region", { name: "Instances and billing" })).toContainText("≈$9.02/mo");
  expect(st.csrfRefused).toBe(0);
});

test("machine detail: metadata and extensions from the node; restart orrery node", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/machines/m-desk");
  const detail = page.getByRole("complementary", { name: "Machine details" });
  await expect(detail).toContainText("Paris, FR");
  await expect(detail).toContainText("1d 2h");
  await expect(detail).toContainText("18 ms");
  await expect(detail).toContainText("git 1.4.0 · web-search 0.3.1 (off)");

  await detail.getByRole("button", { name: "Restart orrery node" }).click();
  await expect(page.locator(".cw-toast", { hasText: "narut-desktop: orrery node is restarting" })).toBeVisible();
  expect(st.writes).toContainEqual({ method: "POST", path: "/machines/m-desk/restart", body: {} });

  // A running session stops from here (the node is told; its row turns done when it reports).
  await detail.getByRole("button", { name: "Stop docs-platform" }).click();
  await expect(page.locator(".cw-toast", { hasText: "docs-platform stopping on narut-desktop" })).toBeVisible();
  expect(st.writes).toContainEqual({ method: "POST", path: "/sessions/m-desk/docs-platform/stop", body: null });
});
