import { expect, Page, test } from "@playwright/test";

/**
 * E2E for the v2 peek overlay — the unblock queue. Alt+N opens it OVER the
 * workspace (dimmed, never replacing the active tab); once open, bare N / ⇧N
 * walk the pending notifications, Ctrl+Enter resolves permissions, and an empty
 * queue reads "Inbox zero".
 *
 * Why Alt+N and not a bare `n`: the file editor is writable, so a global bare
 * letter opened the queue from every non-input surface of an open file (the
 * markdown preview, blame, an image, a freshly opened pane). The bare key now
 * only means "next" INSIDE the overlay.
 *
 * Backend-free: notifications are seeded straight into NotificationStore.
 */

const seedAgent = (id: string, name: string) => `(() => {
  const bar = window.ng.getComponent(document.querySelector("app-top-bar"));
  bar.agentActions["agentsStore"]["store"].upsert({
    id: "${id}", projectId: "p-e2e", tool: "claude", model: "m", name: "${name}",
    task: "", status: "blocked", branch: "agent/${name}", worktree: "", base: "main",
    commits: 0, elapsed: 0, progress: 0, pending: [],
  });
})()`;

const seedPermission = (agentId: string, agentName: string, cmd: string) => `(() => {
  const nc = window.ng.getComponent(document.querySelector("app-notification-center"));
  nc.notifications["store"].push({
    agentId: "${agentId}", agentName: "${agentName}", kind: "permission",
    title: "Permission needed", detail: "${cmd}", tool: "Bash", command: "${cmd}",
  });
})()`;

async function boot(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
  await page.evaluate(seedAgent("e2e-pk1", "alpha"));
  await page.evaluate(seedAgent("e2e-pk2", "beta"));
}

test("Alt+N opens the queue OVER the workspace; Esc closes it — tab unchanged", async ({ page }) => {
  await boot(page);
  await page.keyboard.press("Alt+n");
  await expect(page.locator("app-peek-overlay [role=\"dialog\"]")).toBeVisible();
  // the workspace stays put behind the scrim — the overview is still mounted
  await expect(page.locator("app-overview")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("app-peek-overlay")).toHaveCount(0);
  await expect(page.locator("app-overview")).toBeVisible();
});

test("empty queue shows Inbox zero", async ({ page }) => {
  await boot(page);
  await page.keyboard.press("Alt+n");
  await expect(page.locator("app-peek-overlay")).toContainText("Inbox zero");
  await expect(page.locator("app-peek-overlay")).toContainText("0 pending");
});

test("inside the overlay, N walks the pending queue and ⇧N walks back", async ({ page }) => {
  await boot(page);
  await page.evaluate(seedPermission("e2e-pk1", "alpha", "npm install"));
  await page.evaluate(seedPermission("e2e-pk2", "beta", "rm -rf dist"));
  await page.keyboard.press("Alt+n");
  const peek = page.locator("app-peek-overlay");
  await expect(peek).toContainText("1 of 2");
  await expect(peek).toContainText("alpha");
  await page.keyboard.press("n");
  await expect(peek).toContainText("2 of 2");
  await expect(peek).toContainText("beta");
  await page.keyboard.press("Shift+N");
  await expect(peek).toContainText("1 of 2");
});

test("Ctrl+Enter allows the current permission and advances the queue", async ({ page }) => {
  await boot(page);
  await page.evaluate(seedPermission("e2e-pk1", "alpha", "npm test"));
  await page.evaluate(seedPermission("e2e-pk2", "beta", "npm build"));
  await page.keyboard.press("Alt+n");
  const peek = page.locator("app-peek-overlay");
  await expect(peek).toContainText("1 of 2");
  await page.keyboard.press("Control+Enter");
  // alpha resolved → the queue shrinks to beta's item
  await expect(peek).toContainText("1 of 1");
  await expect(peek).toContainText("beta");
});

test("the pending request renders as the shared notification card", async ({ page }) => {
  await boot(page);
  await page.evaluate(seedPermission("e2e-pk1", "alpha", "cargo check"));
  await page.keyboard.press("Alt+n");
  const card = page.locator("app-peek-overlay app-notification-card");
  await expect(card).toBeVisible();
  await expect(card).toContainText("cargo check");
});

test("Alt+N is inert while typing in an input", async ({ page }) => {
  await boot(page);
  await page.locator("app-sidebar input[placeholder='filter projects, agents…']").click();
  await page.keyboard.press("Alt+n");
  await expect(page.locator("app-peek-overlay")).toHaveCount(0);
});

// ADE-10 makes the bare N "Work the queue" again — but only where nothing is
// typed and nothing is open: the regression a bare `n` once caused (the queue
// opening from an open file's preview pane) stays fixed, because a bare key
// never fires from inside a pane (ade/docs/keys.md).
test("a bare n opens the queue with nothing focused; Alt+N still does", async ({ page }) => {
  await boot(page);
  await page.keyboard.press("n");
  await expect(page.locator("app-peek-overlay [role=\"dialog\"]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("app-peek-overlay")).toHaveCount(0);
  await page.keyboard.press("Alt+n");
  await expect(page.locator("app-peek-overlay [role=\"dialog\"]")).toBeVisible();
});

test("a bare n never opens the queue from inside an open pane", async ({ page }) => {
  await boot(page);
  await page.evaluate(`window.ng.getComponent(document.querySelector("app-top-bar")).ui.openAgent("e2e-pk1", "diff")`);
  const pane = page.locator("app-pane-node").first();
  await expect(pane).toBeVisible();
  // the host is display:contents: focus a box inside it, as a click on a preview would
  await pane.evaluate((el) => {
    const box = el.querySelector("div") as HTMLElement;
    box.tabIndex = -1;
    box.focus();
  });
  expect(await page.evaluate(() => !!document.activeElement?.closest("app-pane-node"))).toBe(true);
  await page.keyboard.press("n");
  await expect(page.locator("app-peek-overlay")).toHaveCount(0);
});

test("the bell dropdown offers Work the queue; it opens the peek", async ({ page }) => {
  await boot(page);
  await page.evaluate(seedPermission("e2e-pk1", "alpha", "ls"));
  // the bell is a <kj-button> host since the kouji migration — title on the host
  await page.locator("app-notification-center [title='Notifications']").first().click();
  await page.getByRole("button", { name: /Work the queue/ }).click();
  await expect(page.locator("app-peek-overlay [role=\"dialog\"]")).toBeVisible();
});

test("status-bar 'need attention' opens the peek, not a tab switch", async ({ page }) => {
  await boot(page);
  await expect(page.locator("app-status-bar")).toContainText("need attention");
  await page.locator("app-status-bar button", { hasText: "need attention" }).click();
  await expect(page.locator("app-peek-overlay [role=\"dialog\"]")).toBeVisible();
  await expect(page.locator("app-overview")).toBeVisible(); // tab untouched
});
