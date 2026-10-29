import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

/** C00: the desktop frame is the shared layout.css one (.o-app > .o-topbar .o-sidebar .o-main .o-status) at 44 / 252 / 24. */
test("desktop shell is the shared frame: top bar 44, sidebar 252, status bar 24", async ({ page }) => {
  await mockCloud(page);
  await page.goto("/machines");
  const shell = page.locator("cw-shell");
  await expect(shell).toHaveClass(/\bo-app\b/);
  const box = async (sel: string) => (await page.locator(sel).first().boundingBox())!;

  const top = await box("cw-shell > .o-topbar");
  expect(top.height).toBe(44);
  expect(top.width).toBe(1440);
  expect(top.y).toBe(0);

  const side = await box("cw-shell > .o-sidebar");
  expect(side.width).toBe(252);
  expect(side.y).toBe(44);

  const status = await box("cw-shell > .o-status");
  expect(status.height).toBe(24);
  expect(status.y + status.height).toBe(908);

  const main = await box("cw-shell > .o-main");
  expect(main.x).toBe(252);
  expect(main.y).toBe(44);
  expect(main.width).toBe(1440 - 252);
  expect(main.height).toBe(908 - 44 - 24);

  // the brand cell fills the sidebar's column, the search pill and avatar sit in the bar
  expect((await box("cw-shell .brand")).width).toBe(252);
  await expect(page.locator("cw-shell > .o-topbar orr-search-pill")).toBeVisible();
  await expect(page.locator("cw-shell > .o-topbar .avatar-link")).toBeVisible();
});

test("the phone layout keeps its own frame (no .o-app)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await mockCloud(page);
  await page.goto("/machines");
  await expect(page.locator("cw-shell")).not.toHaveClass(/\bo-app\b/);
  await expect(page.locator("cw-shell > .o-tabbar")).toBeVisible();
});
