import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("signed out → sign in by magic link → the machines list", async ({ page }) => {
  const st = await mockCloud(page, { signedIn: false });
  await page.goto("/machines");

  // Not signed in: the sign-in page, keeping where we were going.
  await expect(page).toHaveURL(/\/sign-in\?next=%2Fmachines/);
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Continue with GitHub" })).toBeVisible();

  await page.getByLabel("Email").fill("kouji.dev1@example.com");
  await page.getByRole("button", { name: "Email me a sign-in link" }).click();
  await expect(page.getByRole("heading", { name: "Check your inbox" })).toBeVisible();
  expect(st.writes).toContainEqual({ method: "POST", path: "/auth/magic/start", body: { email: "kouji.dev1@example.com" } });

  // The link was opened: the server set the cookie and redirected to `/`.
  st.signedIn = true;
  await page.goto("/");
  await expect(page).toHaveURL(/\/machines$/);
  const cards = page.locator("article.machine-card");
  await expect(cards).toHaveCount(3);
  await expect(cards.nth(1)).toContainText("cloud-orrery-1");
  await expect(cards.nth(1)).toContainText("instance");
  await expect(cards.nth(1)).toContainText("€8.35/mo");
  await expect(page.locator(".needs-banner")).toContainText("api-refactor on cloud-orrery-1");
  await expect(page.locator(".statusbar")).toContainText("2 of 3 machines online");
  await expect(page.locator(".statusbar")).toContainText("1 instance · €8.35/mo");
});
