import { expect, Page, test } from "@playwright/test";

import { blur, boot, frames, seedAgent, seedProject, waitingOnConsent } from "./fixtures/harness";

/**
 * E2E for the deck (design App-01): one rail of harness sessions from a
 * scripted local node — never a CLI agent (decision 0011; the seeded agents
 * stay in IDE mode) — ordered blocked → running → waiting → done, walked with
 * j / k, ⌥N to the next blocked, and the Agent mode ↔ IDE mode switch.
 */

const FIXTURE = {
  running: true,
  script: frames("consent-prompt"),
  sessions: [
    { id: "api-refactor", label: "kouji-dev/orrery", clients: 0, started_ms: 1 },
    { id: "docs-pass", label: "kouji-dev/orrery", clients: 0, started_ms: 2 },
  ],
  history: { "api-refactor": waitingOnConsent() },
};

const cards = (page: Page) => page.getByTestId("deck-card");
const selected = (page: Page) => page.locator("[data-testid=deck-card][aria-selected=true]");

async function deck(page: Page): Promise<void> {
  await boot(page, FIXTURE);
  await seedProject(page, "p-e2e", "payments-service");
  await seedAgent(page, "e2e-d1", "stripe-retry", "running");
  await seedAgent(page, "e2e-d2", "checkout-tests", "done");
  await seedAgent(page, "e2e-d3", "jwt-refresh", "waiting");
  await page.locator(".tb-face").getByRole("radio", { name: "Agent" }).click();
  await expect(page.getByTestId("deck")).toBeVisible();
}

test("the deck shows harness sessions only, blocked first; CLI agents stay in IDE mode", async ({ page }) => {
  await deck(page);
  // 2 harness sessions on the local node; the 3 seeded CLI agents are not on the rail
  await expect(cards(page)).toHaveCount(2);
  const harness = page.locator("[data-testid=deck-card][data-source=harness]");
  await expect(harness).toHaveCount(2);
  await expect(page.locator("[data-testid=deck-card][data-source=agent]")).toHaveCount(0);
  await expect(page.getByTestId("deck")).not.toContainText("stripe-retry");
  // the harness session waiting on consent is blocked, and leads its group
  await expect(page.locator("[data-testid=deck-card][data-status=blocked]")).toContainText("api-refactor");
  await expect(harness.first()).toContainText("api-refactor");
  // a row reads machine and state
  await expect(harness.first().getByTestId("deck-row-meta")).toContainText("local · needs you");
  // the crumb replaces the tabs: the deck, its sessions, who needs you
  await expect(page.getByTestId("deck-crumb")).toContainText("2 sessions");
  await expect(page.getByTestId("deck-crumb")).toContainText("1 need you");
  await expect(page.getByTestId("needs-you-pill")).toHaveAttribute("title", /Needs you · 1 pending/);
  // nothing lost: the CLI agents are in IDE mode
  await page.locator(".tb-face").getByRole("radio", { name: "IDE" }).click();
  await expect(page.locator(".agent-row").filter({ hasText: "stripe-retry" })).toBeVisible();
});

test("j / k walk the rail, ⌥N jumps to the next blocked", async ({ page }) => {
  await deck(page);
  await expect(cards(page)).toHaveCount(2);
  await cards(page).first().click();
  const first = await cards(page).first().getAttribute("id");
  await expect(selected(page)).toHaveAttribute("id", first!);
  await blur(page);
  await page.keyboard.press("j");
  await expect(selected(page)).toHaveAttribute("id", (await cards(page).nth(1).getAttribute("id"))!);
  await page.keyboard.press("k");
  await expect(selected(page)).toHaveAttribute("id", first!);
  await page.keyboard.press("j");
  await expect(selected(page)).toHaveAttribute("id", (await cards(page).nth(1).getAttribute("id"))!);
  await blur(page);
  await page.keyboard.press("Alt+n");
  await expect(selected(page)).toHaveAttribute("data-status", "blocked");
  await expect(selected(page)).toContainText("api-refactor");
});

test("a harness card opens its conversation; consent is answered in it", async ({ page }) => {
  const kjWarnings: string[] = [];
  page.on("console", (m) => {
    if (m.text().includes("[kj] unknown variant")) kjWarnings.push(m.text());
  });
  await deck(page);
  await page.locator("[data-testid=deck-card][data-status=blocked]").click();
  const chat = page.locator(".deck-detail orrery-chat");
  await expect(chat).toBeVisible();
  // One header (App-01): the deck's carries the banner's facts; the chat draws none.
  await expect(chat.locator(".banner")).toHaveCount(0);
  const head = page.getByTestId("deck-head");
  await expect(head.getByTestId("deck-harness")).toBeVisible();
  // A start the node reports as 1 ms (epoch) reads "—", never "497745h 56m".
  await expect(head.locator(".deck-el")).toHaveText("—");
  const consent = chat.locator("orrery-consent");
  await expect(consent).toContainText("rm -rf target");
  await consent.getByRole("button", { name: /allow/i }).first().click();
  await expect(consent).toHaveCount(0);
  // settled: the card is no longer blocked, nobody needs you
  await expect(page.locator("[data-testid=deck-card][data-status=blocked]")).toHaveCount(0);
  // the bell stays at zero (T00: "Needs you · 0")
  await expect(page.getByTestId("needs-you-pill")).toHaveAttribute("title", /Needs you · 0 pending/);
  expect(kjWarnings).toEqual([]);
});

test("Agent mode ↔ IDE mode from the top bar only; the mode is remembered", async ({ page }) => {
  await deck(page);
  await page.locator(".tb-face").getByRole("radio", { name: "IDE" }).click();
  await expect(page.getByTestId("deck")).toHaveCount(0);
  await expect(page.locator(".tab-strip [data-tab-kind=orchestrator]")).toBeVisible();
  await page.locator(".tb-face").getByRole("radio", { name: "Agent" }).click();
  await expect(page.getByTestId("deck")).toBeVisible();
  // the mode switch lives only in the top bar: the Agent toolbar carries no IDE button
  await cards(page).first().click();
  await expect(page.getByTestId("deck-open-ide")).toHaveCount(0);
  // a reload keeps the face it was left in
  await page.locator(".tb-face").getByRole("radio", { name: "Agent" }).click();
  await page.reload();
  await expect(page.getByTestId("deck")).toBeVisible();
});

test("New session opens its dialog in Agent mode: machine → repository → provider → message; the session opens in Agent mode's chat", async ({ page }) => {
  await deck(page);
  await expect(cards(page)).toHaveCount(2);
  await page.getByTestId("deck-new").click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await expect(dialog).toBeVisible();
  const step = dialog.getByTestId("ns-step");
  // machine: this machine, focused; Enter goes on
  await expect(step).toHaveAttribute("data-step", "machine");
  await expect(dialog.getByTestId("ns-machine").first()).toBeFocused();
  await page.keyboard.press("Enter");
  // repository: the ADE's project
  await expect(step).toHaveAttribute("data-step", "repo");
  await expect(dialog.getByTestId("ns-repo").filter({ hasText: "payments-service" })).toBeVisible();
  await page.keyboard.press("Enter");
  // provider: no providers.default on this machine yet
  await expect(step).toHaveAttribute("data-step", "provider");
  await dialog.getByTestId("ns-kind").filter({ hasText: "ollama" }).click();
  await expect(dialog.getByTestId("ns-key")).toHaveCount(0);
  await dialog.getByTestId("ns-model").fill("qwen3:8b");
  await dialog.getByTestId("ns-next").click();
  await expect(step).toHaveAttribute("data-step", "prompt");
  await expect(dialog.getByTestId("ns-saved")).toContainText('providers.default = "ollama"');
  const writes = await page.evaluate(() => (window as unknown as { __ORRERY_HARNESS__: { providerWrites: unknown[] } }).__ORRERY_HARNESS__.providerWrites);
  expect(writes).toEqual([expect.objectContaining({ kind: "ollama", model: "qwen3:8b", apiKey: null })]);
  await expect(dialog.getByTestId("ns-prompt")).toBeFocused();
  await page.keyboard.type("fix the build");
  await page.keyboard.press("Enter");
  // the dialog closes; Agent mode stays, with the new session selected and its chat up
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("deck")).toBeVisible();
  await expect(page.locator(".tab-strip [data-tab-kind=chat]")).toHaveCount(0);
  await expect(cards(page)).toHaveCount(3);
  await expect(selected(page)).toContainText("fixture-1");
  await expect(page.locator("app-harness-chat-panel orrery-chat")).toBeVisible();
});

test("New session: Esc closes the dialog and Agent mode stays", async ({ page }) => {
  await deck(page);
  await page.getByTestId("deck-new").click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("deck")).toBeVisible();
});

test("Changes opens a column beside the session's conversation: files with their letters, the worktree diff, ⌥C, Expand — never IDE mode", async ({ page }) => {
  const changes = (frames("ui-changes") as { name?: string; seq?: number }[]).find((f) => f.name === "orrery.session.changes")!;
  await boot(
    page,
    {
      running: true,
      sessions: [{ id: "notes-pass", label: "/w/notes", clients: 0, started_ms: 1 }],
      history: { "notes-pass": [{ ...changes, seq: 1 }] },
      files: { "/w/notes|new.rs": { old: "", new: "fn main() {}\n" } },
    },
    "deck",
  );
  await page.evaluate(() => localStorage.removeItem("orrery.deck.changes"));
  await expect(page.getByTestId("deck")).toBeVisible();
  await page.getByTestId("deck-card").filter({ hasText: "notes-pass" }).click();
  const chat = page.locator("app-harness-chat-panel orrery-chat");
  await expect(chat).toBeVisible();
  const toggle = page.getByTestId("deck-open-changes");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await expect(toggle).toContainText("2");
  await toggle.click();
  const column = page.getByTestId("deck-changes");
  await expect(column).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  // the chat stays on the left: no "Back to chat", no replaced view
  await expect(chat).toBeVisible();
  await expect(page.getByTestId("sc-back")).toHaveCount(0);
  await expect(column.locator(".o-changes__row[data-path='new.rs'] .o-state")).toHaveText("A");
  // a file: the column with its diff, the worktree's, syntax-highlighted
  await column.locator(".o-changes__row[data-path='new.rs']").click();
  await expect(column).toHaveAttribute("data-state", "expanded");
  await expect(page.getByTestId("cp-file-bar")).toContainText("new.rs");
  await expect(column.locator("orr-diff")).toContainText("fn main() {}");
  await expect(column.locator("orr-diff .tk-kw").first()).toHaveText("fn");
  // E: the Expand review, Esc back
  await blur(page);
  await page.keyboard.press("e");
  const dialog = page.locator("orr-changes-expand");
  await expect(dialog).toContainText("Review · notes-pass");
  await expect(dialog.getByTestId("expand-path")).toHaveText("new.rs");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  // ⌥C cycles: expanded → collapsed → column; the state is kept across a reload
  await blur(page);
  await page.keyboard.press("Alt+c");
  await expect(column).toBeHidden();
  await page.keyboard.press("Alt+c");
  await expect(column).toHaveAttribute("data-state", "column");
  expect(await page.evaluate(() => localStorage.getItem("orrery.deck.changes"))).toBe("column");
  // still Agent mode
  await expect(page.locator(".tb-face").getByRole("radio", { name: "Agent" })).toHaveAttribute("aria-checked", "true");
});
