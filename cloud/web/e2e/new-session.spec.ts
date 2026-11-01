import { expect, test } from "@playwright/test";

import { CLIENT_TOKEN, mockCloud } from "./mock-api";

test("new session → repo first → run on → agent → first message → session view with the chat over the relay", async ({ page }) => {
  const st = await mockCloud(page, { scenario: "text-only" });
  await page.goto("/machines");
  await expect(page.locator("article.machine-card")).toHaveCount(3);

  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await expect(dialog).toBeVisible();

  // Run on: online machines only, the repo-present dot, the instance glyph.
  const choices = dialog.getByRole("radio");
  await expect(choices).toHaveCount(2);
  await dialog.locator("#ns-repo").fill("kouji-dev/orrery");
  await dialog.getByRole("radio", { name: /cloud-orrery-1/ }).click();
  await expect(dialog).toContainText("Container from orrery-universal");
  // The first message is required by the server: Start waits for it.
  await expect(dialog.getByRole("button", { name: "Start session" })).toBeDisabled();
  await dialog.locator("textarea").fill("Add rate limiting to the public API routes.");
  await dialog.getByRole("button", { name: "Start session" }).click();

  await expect(page).toHaveURL(/\/sessions\/m-cloud1\/session-4$/);
  const start = st.writes.find((w) => w.path === "/sessions");
  expect(start?.body).toEqual({ machine_id: "m-cloud1", repo: "kouji-dev/orrery", agent: "default", prompt: "Add rate limiting to the public API routes." });
  await expect(page.locator(".cw-toast", { hasText: "Started session-4 on cloud-orrery-1" })).toBeVisible();

  // The chat (@getorrery/chat) draws the stream the relay mock plays.
  await expect(page.locator("orrery-chat")).toBeVisible();
  await expect(page.getByRole("log", { name: "Transcript" })).not.toBeEmpty();
  await expect(page.locator("orrery-session-rail")).toBeVisible();
  // The chat presented a relay ticket in its Hello.
  expect(st.hellos[0]).toMatchObject({ token: CLIENT_TOKEN, session: "session-4" });
  // A ticket for this one session, not an account-wide paired token.
  expect(st.writes).toContainEqual({ method: "POST", path: "/relay/ticket", body: { machine_id: "m-cloud1", session_id: "session-4" } });
  expect(st.writes.some((w) => w.path.startsWith("/pair/"))).toBe(false);
  expect(st.csrfRefused).toBe(0);

  // Attach a file (harness decision 0050): the picker's files wait as removable chips.
  const chat = page.locator("orrery-chat");
  await expect(chat.getByRole("button", { name: "Attach a file" })).toBeVisible();
  await chat.locator('input[type="file"]').setInputFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from("# plan") });
  const chips = chat.getByRole("list", { name: "Files to send" }).getByRole("listitem");
  await expect(chips).toHaveCount(1);
  await expect(chips.first()).toContainText("notes.md");
  await chat.getByRole("button", { name: "Remove notes.md" }).click();
  await expect(chips).toHaveCount(0);
});

test("new session on a machine that went offline says what to do", async ({ page }) => {
  await mockCloud(page, { offlineOnStart: ["m-desk"] });
  await page.goto("/machines");
  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await dialog.getByRole("radio", { name: /narut-desktop/ }).click();
  await dialog.locator("textarea").fill("Fix the flaky test.");
  await dialog.getByRole("button", { name: "Start session" }).click();
  await expect(dialog.getByRole("alert")).toContainText("narut-desktop went offline");
  await expect(dialog.getByRole("alert")).toContainText("orrery node");
});

test("new session runs the profile picked, and says nothing of one when it is default (platform decision 0017 §3)", async ({ page }) => {
  const now = Math.floor(Date.now() / 1000);
  const st = await mockCloud(page, {
    scenario: "text-only",
    user: [{ key: "profile.work.model", value: "m1", secret: false, masked: null, updated_at: now }],
  });
  await page.goto("/machines");
  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await dialog.locator("#ns-repo").fill("kouji-dev/orrery");
  await dialog.getByRole("radio", { name: /cloud-orrery-1/ }).click();
  const picker = dialog.getByLabel("Profile");
  await expect(picker).toContainText("default");
  await picker.click();
  await page.getByRole("option", { name: "work" }).click();
  await dialog.locator("textarea").fill("Check the profile.");
  await dialog.getByRole("button", { name: "Start session" }).click();
  await expect(page).toHaveURL(/\/sessions\/m-cloud1\//);
  const start = st.writes.find((w) => w.path === "/sessions");
  expect(start?.body).toMatchObject({ machine_id: "m-cloud1", profile: "work" });
});
