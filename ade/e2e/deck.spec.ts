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
  await expect(page.locator("[data-testid=deck-card][data-status=blocked] .deck-el")).toHaveText("—");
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

test("Changes opens the session's review in agent mode: the files, the worktree diff, Esc back — never the Full IDE", async ({ page }) => {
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
  await expect(page.getByTestId("deck")).toBeVisible();
  await page.getByTestId("deck-card").filter({ hasText: "notes-pass" }).click();
  await expect(page.locator("app-harness-chat-panel orrery-chat")).toBeVisible();
  await page.getByTestId("deck-open-changes").click();
  const review = page.locator("app-session-changes");
  await expect(review).toBeVisible();
  await expect(review.getByTestId("sc-file")).toHaveText([/src\/a\.rs/, /new\.rs/]);
  await expect(page.locator("app-harness-chat-panel orrery-chat")).toBeHidden();
  // a file the conversation never edited: the review says so
  await expect(review.getByTestId("sc-nodiff")).toContainText("src/a.rs");
  // ↓ to the next file: its worktree diff, drawn by the chat's edit card
  await review.getByTestId("sc-list").focus();
  await page.keyboard.press("ArrowDown");
  await expect(review.getByTestId("sc-diff")).toContainText("fn main() {}");
  // still agent mode: no IDE tab, no face switch
  await expect(page.locator(".tb-face").getByRole("radio", { name: "Agent" })).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("Escape");
  await expect(review).toBeHidden();
  await expect(page.locator("app-harness-chat-panel orrery-chat")).toBeVisible();
});

test("Changes of an external agent: its worktree review in agent mode, Esc back to the terminal — never the IDE mode", async ({ page }) => {
  await deck(page);
  // the agent's worktree: two changed files, and its diff read (`agent_diff`)
  await page.evaluate(() => {
    const bar = (window as unknown as { ng: { getComponent(e: Element | null): Record<string, Record<string, unknown>> } }).ng.getComponent(document.querySelector("app-top-bar"));
    const actions = bar["agentActions"]!;
    (actions["agentsStore"] as { diff: unknown }).diff = (_id: string, path: string) =>
      Promise.resolve(path === "src/retry.ts" ? { old: "const tries = 1;\n", new: "const tries = 3;\n", lang: "ts" } : { old: "", new: "export {};\n", lang: "ts" });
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
  const review = page.locator("app-agent-changes app-session-changes");
  await expect(review).toBeVisible();
  await expect(review.getByTestId("sc-file")).toHaveText([/src\/retry\.ts/, /src\/new\.ts/]);
  await expect(review.getByTestId("sc-diff")).toContainText("const tries = 3;");
  await expect(page.locator(".deck-conv app-terminal")).toBeHidden();
  // ↓ to the next file: its worktree diff
  await review.getByTestId("sc-list").focus();
  await page.keyboard.press("ArrowDown");
  await expect(review.getByTestId("sc-diff")).toContainText("export {};");
  // still agent mode: the Deck face, no IDE
  await expect(page.locator(".tb-face").getByRole("radio", { name: "Agent" })).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("Escape");
  await expect(review).toBeHidden();
  await expect(page.locator(".deck-conv app-terminal")).toBeVisible();
  // no IDE button inside the review either: the mode switch lives only in the top bar
  await page.getByTestId("deck-open-changes").click();
  await expect(page.getByTestId("sc-open-ide")).toHaveCount(0);
});
