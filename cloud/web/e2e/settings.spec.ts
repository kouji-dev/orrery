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

  // Every setting is a shared row (`orr-row` in an `orr-set-group`), the config key beside its label.
  await expect(notifications.locator("orr-set-group orr-row .o-set-row__key").first()).toContainText("notify.");
  await expect(page.getByRole("region", { name: "SSH keys" }).getByLabel("Add a public key")).toBeVisible();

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

test("settings: close the account by typing its email; sign-in says it is done and links the legal texts", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/settings");
  const account = page.getByRole("region", { name: "Account" });
  await expect(account.getByRole("link", { name: "Privacy notice" })).toHaveAttribute("href", "/legal/privacy");
  await account.getByRole("button", { name: "Close account…" }).click();

  const dialog = page.getByRole("alertdialog", { name: "Close your account" });
  await expect(dialog).toContainText("1 instance: servers and disks deleted, billing stopped");
  const confirm = dialog.getByRole("button", { name: "Close account" });
  await expect(confirm).toBeDisabled();
  await dialog.getByLabel(/to confirm/).fill("someone@else.com");
  await expect(confirm).toBeDisabled();
  await dialog.getByLabel(/to confirm/).fill("Kouji.Dev1@example.com");
  await confirm.click();

  await expect(page).toHaveURL(/\/sign-in\?closed=1$/);
  await expect(page.getByTestId("closed")).toContainText("Your account is closed");
  expect(st.writes).toContainEqual({ method: "DELETE", path: "/account", body: { confirm: "Kouji.Dev1@example.com" } });
  const legal = page.getByRole("navigation", { name: "Legal" });
  await expect(legal.getByRole("link", { name: "Terms" })).toHaveAttribute("href", "/legal/terms");
  await expect(legal.getByRole("link", { name: "Refunds" })).toHaveAttribute("href", "/legal/refunds");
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
