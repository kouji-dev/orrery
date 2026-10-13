import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("pair approval shows where and when the request came from (review I1)", async ({ page }) => {
  await mockCloud(page);
  await page.goto("/pair?code=ABCD-EFGH");
  await expect(page.getByRole("heading", { name: "Pair a device" })).toBeVisible();
  await expect(page.locator(".pair-who")).toContainText("studio-pc");
  await expect(page.locator(".pair-origin")).toHaveText("From 198.51.100.7, 2m ago");
  await expect(page.getByRole("button", { name: "Approve" })).toBeVisible();
});
