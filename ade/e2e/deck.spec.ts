import { expect, Page, test } from "@playwright/test";

import { blur, boot, frames, seedAgent, seedProject, waitingOnConsent } from "./fixtures/harness";

/**
 * E2E for the deck (design App-01): one rail for every agent — external
 * agents seeded into the store, harness sessions from a scripted local node —
 * ordered blocked → running → waiting → done, walked with j / k, ⌥N to the
 * next blocked, and the Agent mode ↔ IDE mode switch in the top bar.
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

test("the deck shows every agent, harness sessions too, blocked first", async ({ page }) => {
  await deck(page);
  // 3 external agents + 2 harness sessions on the local node
  await expect(cards(page)).toHaveCount(5);
  // the harness session waiting on consent is blocked, and leads its group
  const harness = page.locator("[data-testid=deck-card][data-source=harness]");
  await expect(harness).toHaveCount(2);
  await expect(page.locator("[data-testid=deck-card][data-status=blocked]")).toContainText("api-refactor");
  await expect(harness.first()).toContainText("api-refactor");
  // the project's group runs running → waiting → done
  await expect(page.getByTestId("deck")).toContainText("payments-service");
  const agents = page.locator("[data-testid=deck-card][data-source=agent]");
  await expect(agents.nth(0)).toContainText("stripe-retry");
  await expect(agents.nth(1)).toContainText("jwt-refresh");
  await expect(agents.nth(2)).toContainText("checkout-tests");
  // the crumb replaces the tabs: the deck, its agents, who needs you
  await expect(page.getByTestId("deck-crumb")).toContainText("5 agents");
  await expect(page.getByTestId("deck-crumb")).toContainText("1 need you");
  await expect(page.getByTestId("needs-you-pill")).toHaveAttribute("title", /Needs you · 1 pending/);
});

test("j / k walk the rail, ⌥N jumps to the next blocked", async ({ page }) => {
  await deck(page);
  await expect(cards(page)).toHaveCount(5);
  await cards(page).first().click();
  const first = await cards(page).first().getAttribute("id");
  await expect(selected(page)).toHaveAttribute("id", first!);
  await blur(page);
  await page.keyboard.press("j");
  await expect(selected(page)).toHaveAttribute("id", (await cards(page).nth(1).getAttribute("id"))!);
  await page.keyboard.press("j");
  await expect(selected(page)).toHaveAttribute("id", (await cards(page).nth(2).getAttribute("id"))!);
  await page.keyboard.press("k");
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
  await page.locator("[data-testid=deck-card][data-source=agent]").first().click();
  await expect(page.getByTestId("deck-open-ide")).toHaveCount(0);
  // a reload keeps the face it was left in
  await page.locator(".tb-face").getByRole("radio", { name: "Agent" }).click();
  await page.reload();
  await expect(page.getByTestId("deck")).toBeVisible();
});

test("Spawn from the deck opens the spawn dialog", async ({ page }) => {
  await deck(page);
  await page.getByTestId("deck-spawn").click();
  await expect(page.getByRole("dialog")).toContainText(/spawn/i);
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

test("an external agent's changes: worktree diff beside the terminal, a line comment into the review queue, Open file and Commit dialogs", async ({ page }) => {
  await deck(page);
  await page.evaluate(() => localStorage.removeItem("orrery.deck.changes"));
  await page.evaluate(() => {
    const bar = (window as unknown as { ng: { getComponent(e: Element | null): Record<string, Record<string, unknown>> } }).ng.getComponent(document.querySelector("app-top-bar"));
    const actions = bar["agentActions"]!;
    (actions["agentsStore"] as { diff: unknown }).diff = (_id: string, path: string) =>
      Promise.resolve(path === "src/retry.ts" ? { old: "const tries = 1;\n", new: "const tries = 3;\n", lang: "ts" } : path === "src/new.ts" ? { old: "", new: "export {};\n", lang: "ts" } : { old: "# readme\n", new: "# readme\n", lang: "md" });
    const work = actions["work"] as { patch(m: unknown, id: string, v: unknown): void; changesMap: unknown };
    work.patch(work.changesMap, "e2e-d1", {
      status: "ready",
      data: [
        { path: "src/retry.ts", add: 1, del: 1, state: "M" },
        { path: "src/new.ts", add: 1, del: 0, state: "A" },
      ],
    });
  });
  await page.locator("[data-testid=deck-card][data-source=agent]").filter({ hasText: "stripe-retry" }).click();
  await expect(page.locator(".deck-conv app-terminal")).toBeVisible();
  await page.getByTestId("deck-open-changes").click();
  const column = page.getByTestId("deck-changes");
  await column.locator(".o-changes__row[data-path='src/retry.ts']").click();
  await expect(column.locator("orr-diff")).toContainText("const tries = 3;");
  // the terminal stays beside it
  await expect(page.locator(".deck-conv app-terminal")).toBeVisible();
  // Commit: the dialog, its files checked, nothing committed on Cancel
  await page.getByTestId("deck-commit").click();
  const commit = page.getByTestId("commit-dialog");
  await expect(commit).toContainText("Commit on");
  await expect(commit.getByTestId("commit-file")).toHaveCount(2);
  await expect(commit.getByTestId("commit-count")).toHaveText("2 of 2 files");
  await commit.getByTestId("commit-file").first().locator("input").uncheck();
  await expect(commit.getByTestId("commit-count")).toHaveText("1 of 2 files");
  await commit.getByRole("button", { name: "Cancel" }).click();
  await expect(commit).toHaveCount(0);
  // Open file: read-only, the changed file as its diff
  await page.getByTestId("deck-open-file").click();
  const files = page.getByTestId("open-file-dialog");
  await expect(files).toContainText("read-only");
  await files.locator(".o-changes__row[data-path='src/retry.ts']").click();
  await expect(files.getByTestId("of-note")).toHaveText("modified in this worktree");
  await expect(files.locator("orr-diff")).toContainText("const tries = 3;");
  await page.keyboard.press("Escape");
  await expect(files).toHaveCount(0);
  // a line number: a comment for the agent, into the same queue as IDE mode
  await column.locator("orr-diff button.o-diff__num").filter({ hasText: "1" }).first().click();
  await expect(column.locator(".o-diff__comment label")).toContainText("Comment for stripe-retry on src/retry.ts:L1");
  await column.locator(".o-diff__comment textarea").fill("keep it at 3");
  await column.locator(".o-diff__comment").getByText("Add to review").click();
  await expect(column.locator("orr-diff")).toContainText("in review");
  await expect(page.getByRole("button", { name: "Feedback" })).toContainText("1");
  await expect(page.locator(".tb-face").getByRole("radio", { name: "Agent" })).toHaveAttribute("aria-checked", "true");
});
