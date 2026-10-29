import { expect, test } from "@playwright/test";

import { blur, boot, frames, seedProject } from "./fixtures/harness";

/**
 * E2E for Agent mode on the harness, end to end (platform plan 09, "Verified"):
 * New session → machine → repository → (provider step skipped: configured) →
 * first message → the chat (no terminal) → consent answered in it → the
 * session's changes column → Commit → `workspace.commit` on the node → the sha.
 * A scripted node (fixture-backend.ts): no `orrery`, no network, no model.
 */

const changed = (frames("ui-changes") as { name?: string; value?: unknown }[]).find((f) => f.name === "orrery.session.changes")!;

// the consent turn, then the session's changes once the prompt is settled
const script = [...frames("consent-prompt"), { type: "CUSTOM", name: "orrery.session.changes", value: changed.value }];

type Probe = { __ORRERY_HARNESS__: { sent: Record<string, unknown>[] } };

test("Agent mode: New session → chat → consent → changes → Commit reaches the node", async ({ page }) => {
  await boot(page, { running: true, script, sessions: [], providers: { default: "ollama" } }, "deck");
  await seedProject(page, "p-e2e", "payments-service");
  await page.evaluate(() => localStorage.removeItem("orrery.deck.changes"));
  await expect(page.getByTestId("deck")).toBeVisible();

  // New session: machine → repository → (no provider step) → first message
  await page.getByTestId("deck-empty-new").click();
  const dialog = page.getByTestId("new-session-dialog");
  const step = dialog.getByTestId("ns-step");
  await expect(step).toHaveAttribute("data-step", "machine");
  await page.keyboard.press("Enter");
  await expect(step).toHaveAttribute("data-step", "repo");
  await expect(dialog.getByTestId("ns-repo").filter({ hasText: "payments-service" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(step).toHaveAttribute("data-step", "prompt");
  await expect(dialog.getByTestId("ns-provider-line")).toContainText("ollama");
  await page.keyboard.type("remove the build directory");
  await page.keyboard.press("Enter");

  // the session opens in Agent mode's chat: no terminal anywhere
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("deck")).toBeVisible();
  await expect(page.getByTestId("deck-card")).toHaveCount(1);
  const chat = page.locator("app-harness-chat-panel orrery-chat");
  await expect(chat).toBeVisible();
  await expect(page.locator(".xterm, app-terminal")).toHaveCount(0);

  // the node ran the first message and asks for consent, answered in the chat
  const consent = chat.locator("orrery-consent");
  await expect(consent).toContainText("rm -rf target");
  await consent.getByRole("button", { name: /allow/i }).first().click();
  await expect(consent).toHaveCount(0);

  // the changes column shows the session's files
  const toggle = page.getByTestId("deck-open-changes");
  await expect(toggle).toContainText("2");
  await toggle.click();
  const column = page.getByTestId("deck-changes");
  await expect(column.locator(".o-changes__row[data-path='new.rs'] .o-state")).toHaveText("A");
  await expect(column.locator(".o-changes__row[data-path='src/a.rs']")).toBeVisible();
  await expect(page.locator(".xterm, app-terminal")).toHaveCount(0);

  // Ctrl+Enter opens Commit on the session's files; Commit sends workspace.commit
  await blur(page);
  await page.keyboard.press("Control+Enter");
  const commit = page.getByTestId("commit-dialog");
  await expect(commit).toBeVisible();
  await expect(commit.getByTestId("commit-file")).toHaveCount(2);
  await commit.getByTestId("commit-msg").fill("remove the build directory");
  await commit.getByTestId("commit-go").click();

  // the node got the request, and the person is told the sha
  await expect(commit).toHaveCount(0);
  await expect(page.locator("app-status-bar")).toContainText("Committed abc1234");
  const sent = await page.evaluate(() => (window as unknown as Probe).__ORRERY_HARNESS__.sent.filter((r) => r["t"] === "workspace.commit"));
  expect(sent).toHaveLength(1);
  expect(sent[0]).toMatchObject({ t: "workspace.commit", session: "fixture-1", message: "remove the build directory" });
  expect(sent[0]!["paths"]).toBeUndefined();
});
