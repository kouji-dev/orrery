import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

test("new session → repo first → run on → session view with the chat", async ({ page }) => {
  const st = await mockCloud(page, { scenario: "text-only" });
  await page.goto("/machines");
  await expect(page.locator("article.machine-card")).toHaveCount(3);

  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await expect(dialog).toBeVisible();

  // Run on: online machines only, the repo-present dot, the instance glyph.
  const choices = dialog.getByRole("radio");
  await expect(choices).toHaveCount(2);
  await dialog.getByRole("radio", { name: /cloud-orrery-1/ }).click();
  await expect(dialog).toContainText("Container from orrery-universal");
  await dialog.locator("textarea").fill("Add rate limiting to the public API routes.");
  await dialog.getByRole("button", { name: "Start session" }).click();

  await expect(page).toHaveURL(/\/sessions\/m-cloud1\/session-4$/);
  const start = st.writes.find((w) => w.path === "/sessions");
  expect(start?.body).toMatchObject({ machine_id: "m-cloud1", agent: "main", prompt: "Add rate limiting to the public API routes." });
  await expect(page.locator(".cw-toast", { hasText: "Started session-4 on cloud-orrery-1" })).toBeVisible();

  // The chat (@orrery/chat) draws the stream the relay mock plays.
  await expect(page.locator("orrery-chat")).toBeVisible();
  await expect(page.getByRole("log", { name: "Transcript" })).not.toBeEmpty();
  await expect(page.locator("orrery-session-rail")).toBeVisible();
});

test("new session on a server that cannot start one says why", async ({ page }) => {
  await mockCloud(page, { canStartSessions: false });
  await page.goto("/machines");
  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await dialog.getByRole("button", { name: "Start session" }).click();
  await expect(dialog.getByRole("alert")).toContainText("sessions start through the relay");
});
