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

test("signed out: the pairing code survives the sign-in", async ({ page }) => {
  const st = await mockCloud(page, { signedIn: false });
  await page.goto("/pair?code=ABCD-EFGH");
  await expect(page).toHaveURL((u) => u.pathname === "/sign-in" && u.searchParams.get("next") === "/pair?code=ABCD-EFGH");
  await page.getByLabel("Email").fill("kouji.dev1@example.com");
  await page.getByRole("button", { name: "Email me a sign-in link" }).click();
  await expect(page.getByRole("heading", { name: "Check your inbox" })).toBeVisible();

  // The link was opened: the server set the cookie and redirected to `/`.
  st.signedIn = true;
  await page.goto("/");
  await expect(page).toHaveURL(/\/pair\?code=ABCD-EFGH$/);
  await expect(page.locator(".pair-who")).toContainText("studio-pc");
});
