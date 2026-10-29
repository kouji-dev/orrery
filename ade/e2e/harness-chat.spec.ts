import { readFileSync } from "node:fs";
import { join } from "node:path";

import { expect, Page, test } from "@playwright/test";

/**
 * E2E for the chat on the harness (platform plan 05), against the dev server.
 *
 * The browser build has no Tauri backend, so the local node is a scripted
 * one: `window.__ORRERY_HARNESS_FIXTURE__`, set before boot, makes the dev
 * build use `FixtureHarnessBackend` (src/app/harness-chat/fixture-backend.ts)
 * in place of the Tauri commands. Its turn is the `consent-prompt`
 * conformance scenario: no `orrery`, no network, no model.
 */

function frames(name: string): unknown[] {
  const text = readFileSync(join(__dirname, "../../harness/clients/conformance", `${name}.jsonl`), "utf8");
  return text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l.startsWith("{"))
    .map((l) => JSON.parse(l) as { ev?: unknown })
    .flatMap((v) => (v.ev ? [v.ev] : []));
}

const FIXTURE = {
  sessions: [
    { id: "api-refactor", label: "kouji-dev/orrery", clients: 1, started_ms: 1 },
    { id: "docs-pass", label: "kouji-dev/docs", clients: 0, started_ms: 2 },
  ],
  script: frames("consent-prompt"),
};

async function boot(page: Page, fixture: unknown = FIXTURE): Promise<void> {
  await page.addInitScript((f) => {
    (window as unknown as { __ORRERY_HARNESS_FIXTURE__: unknown }).__ORRERY_HARNESS_FIXTURE__ = f;
  }, fixture);
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
}

/** Open a chat tab from the command palette, the way a person would. */
async function openChat(page: Page): Promise<void> {
  // A focused terminal swallows Ctrl chords: start from the document.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Control+Shift+P");
  await expect(page.locator(".kj-command-palette__input")).toBeFocused();
  await page.keyboard.type("Harness Chat");
  // the unfiltered list already holds the row: wait for the filter to put it
  // first, then take it (Enter on a stale list ran whatever was first)
  const row = page.locator(".kj-command-palette__list [role=option]").first();
  await expect(row).toContainText("New Harness Chat");
  await row.click();
  await expect(page.locator("app-harness-session-picker")).toBeVisible();
}

test("the picker starts the local node and lists its sessions", async ({ page }) => {
  await boot(page);
  await openChat(page);
  const local = page.getByTestId("hc-local");
  await expect(local).toContainText("node f1x7ure0 · v0.0.0-fixture · started now");
  await expect(page.getByTestId("hc-session")).toHaveCount(2);
  await expect(page.getByTestId("hc-session").first()).toContainText("api-refactor");
  // the tab says what it is
  await expect(page.locator(".tab-strip")).toContainText("Chat");
});

test("a fixture turn on the local node: drawn, consent answered, settled", async ({ page }) => {
  await boot(page);
  await openChat(page);
  await page.getByTestId("hc-session").first().click();
  await expect(page.getByTestId("hc-address")).toHaveText("api-refactor");
  const chat = page.locator("orrery-chat");
  await expect(chat).toBeVisible();

  await chat.locator("textarea").first().fill("clean the build");
  await chat.locator("textarea").first().press("Enter");
  await expect(chat).toContainText("I will remove the build directory.");
  const consent = page.locator("orrery-consent");
  await expect(consent).toBeVisible();
  await expect(consent).toContainText("rm -rf target");

  await consent.getByRole("button", { name: /allow/i }).first().click();
  await expect(consent).toHaveCount(0);
  // the tab title follows the session
  await expect(page.locator(".tab-strip")).toContainText("api-refactor");
});

test("Attach a file: a chip, removable, sent as an AG-UI content part with the message", async ({ page }) => {
  await boot(page);
  await openChat(page);
  await page.getByTestId("hc-session").first().click();
  const chat = page.locator("orrery-chat");
  await expect(chat).toBeVisible();
  await expect(chat.getByRole("button", { name: "Attach a file" })).toBeVisible();

  const picker = chat.locator('input[type="file"]');
  await picker.setInputFiles([
    { name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from("# plan\nship it\n") },
    { name: "scratch.txt", mimeType: "text/plain", buffer: Buffer.from("drop me") },
  ]);
  const chips = chat.getByRole("list", { name: "Files to send" }).getByRole("listitem");
  await expect(chips).toHaveCount(2);
  await expect(chips.first()).toContainText("notes.md");
  await chat.getByRole("button", { name: "Remove scratch.txt" }).click();
  await expect(chips).toHaveCount(1);

  // Over the limit: said in place, not added.
  await picker.setInputFiles({ name: "big.bin", mimeType: "application/octet-stream", buffer: Buffer.alloc(6 * 1024 * 1024) });
  await expect(chat.getByRole("alert")).toHaveText("big.bin is 6.0 MB: files up to 5.0 MB can be attached");
  await expect(chips).toHaveCount(1);

  await chat.locator("textarea").first().fill("clean the build");
  await chat.locator("textarea").first().press("Enter");
  await expect(chat).toContainText("I will remove the build directory.");
  await expect(chat.getByRole("list", { name: "Files to send" })).toHaveCount(0);
  await expect(chat.locator('[data-kind="user"] .o-attachments--sent')).toContainText("notes.md");

  const submit = await page.evaluate(
    () =>
      (window as unknown as { __ORRERY_HARNESS__: { sent: { t: string; input?: unknown }[] } }).__ORRERY_HARNESS__.sent.find((r) => r.t === "turn.submit")?.input,
  );
  expect(submit).toEqual({
    text: "clean the build",
    parts: [
      {
        type: "document",
        source: { type: "data", value: Buffer.from("# plan\nship it\n").toString("base64"), mimeType: "text/markdown" },
        metadata: { filename: "notes.md" },
      },
    ],
  });
});

test("a new session, repository first, with its first message", async ({ page }) => {
  await boot(page);
  await openChat(page);
  await page.getByTestId("hc-new").click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("Repository");
  await dialog.getByTestId("hc-first").locator("textarea").fill("remove the build directory");
  await dialog.getByTestId("hc-first").locator("textarea").press("Control+Enter");
  await expect(page.getByTestId("hc-address")).toHaveText("fixture-1");
  // `sessions.new` took the repository and the first message: the node ran it
  await expect(page.locator("orrery-consent")).toBeVisible();
  await page.getByTestId("hc-switch").click();
  await expect(page.locator("app-harness-session-picker")).toBeVisible();
  await expect(page.getByTestId("hc-session")).toHaveCount(3);
});

test("a node that will not start says why, and offers a retry", async ({ page }) => {
  await boot(page, { ...FIXTURE, startFails: "no harness `orrery` found: install the Orrery Harness CLI, or set ORRERY_HARNESS_BIN to its path" });
  await openChat(page);
  await expect(page.getByTestId("hc-local").getByRole("alert")).toContainText("ORRERY_HARNESS_BIN");
  await expect(page.getByTestId("hc-local").getByRole("button", { name: "Retry" })).toBeVisible();
});

test("another machine asks for the Orrery Cloud sign-in first (relay-session.spec covers the rest)", async ({ page }) => {
  await boot(page);
  await openChat(page);
  const relay = page.getByTestId("hc-relay");
  await expect(relay).toContainText("Sign in to Orrery Cloud");
  await expect(relay.getByTestId("cloud-sign-in-start").locator("button")).toBeDisabled();
  await relay.getByTestId("cloud-relay").locator("input").fill("https://relay.example");
  await expect(relay.getByTestId("cloud-sign-in-start").locator("button")).toBeEnabled();
});
