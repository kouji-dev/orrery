import { expect, Page, test } from "@playwright/test";

/**
 * E2E for the bottom tool window (IntelliJ-style dock) and its git panels:
 * the dock opens from the registry keybindings/palette (closed by default),
 * the tab strip renders git panels first with the accent underline, the
 * scope selectors follow the seeded project/worktree, and the LIVE branch /
 * local-history panels (A3.2 / B4.4) render honest empty states when the
 * backend is absent.
 *
 * Backend-free: every invoke rejects, so the specs assert chrome, real
 * seeded-store data, and disabled/empty states — never fake git data.
 */

const seedAgent = (id: string, name: string) => `(() => {
  const bar = window.ng.getComponent(document.querySelector("app-top-bar"));
  bar.agentActions["agentsStore"]["store"].upsert({
    id: "${id}", projectId: "p-e2e", tool: "claude", model: "m", name: "${name}",
    task: "", status: "idle", branch: "agent/${name}", worktree: "", base: "main",
    commits: 0, elapsed: 0, progress: 0, pending: [],
  });
})()`;

/** Seed a project through the top bar's ProjectActionsService handle. The dock
 *  no longer holds one of its own — its scope comes from a ScopeSelection. */
const seedProject = `(() => {
  const bar = window.ng.getComponent(document.querySelector("app-top-bar"));
  bar.projects["projectsStore"]["store"].upsert({
    id: "p-e2e", name: "e2e-proj", path: "", icon: "box", color: "#a855f7",
    folderExists: true, hasGit: true, branch: "main", branches: ["main", "dev"],
  });
})()`;

async function ready(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
}

/** Open the dock (any panel) and seed project + agent into its scope. */
async function openSeeded(page: Page): Promise<void> {
  await ready(page);
  await page.evaluate(seedAgent("e2e-tw1", "e2e-tw"));
  await page.keyboard.press("Control+Shift+G");
  await expect(page.locator("app-tool-window")).toHaveCount(1);
  await page.evaluate(seedProject);
}

test("Ctrl+Shift+G toggles the dock on Git Graph; closed by default", async ({ page }) => {
  await ready(page);
  // closed by default
  await expect(page.locator("app-tool-window")).toHaveCount(0);

  await page.keyboard.press("Control+Shift+G");
  const dock = page.locator("app-tool-window");
  await expect(dock).toHaveCount(1);

  // git panels first in the tab strip
  await expect(dock.getByRole("tab", { name: "Git Graph" })).toBeVisible();
  await expect(dock.getByRole("tab", { name: "Branches" })).toBeVisible();
  await expect(dock.getByRole("tab", { name: "Local History" })).toBeVisible();
  // the strip is <kj-tabs> now — the active tab is the aria-selected one, and
  // kouji draws the underline from it (no hand-rolled .tab-ind span)
  await expect(dock.getByRole("tab", { name: "Git Graph" })).toHaveAttribute("aria-selected", "true");
  // no agents yet → the graph panel asks for a worktree scope (no fake rows)
  await expect(dock.locator("app-commit-graph-panel")).toContainText("select a worktree");

  // same binding toggles the dock away (IntelliJ behavior)
  await page.keyboard.press("Control+Shift+G");
  await expect(dock).toHaveCount(0);
});

test("the palette lists and runs the tool-window commands", async ({ page }) => {
  await ready(page);
  await page.keyboard.press("Control+Shift+P");
  // visible is not enough: the palette focuses its input in a microtask after
  // render, and a keystroke that lands before that goes to the document —
  // where the app's own shortcuts eat it and can close the palette outright
  await expect(page.locator(".kj-command-palette__input")).toBeFocused();
  await page.keyboard.type("commit graph");
  await expect(page.locator(".kj-command-palette__shell")).toContainText("Show Commit Graph");
  // Enter runs whatever row is HIGHLIGHTED — wait for the palette to settle on
  // one, or a loaded machine can press Enter between the query landing and the
  // list re-rendering under it.
  // …and on THIS row: a highlight left on a row from a partial query ("commit
  // gr…" can rank a disabled command first) makes Enter a no-op that keeps
  // the palette open (pick() ignores disabled commands).
  await expect(page.locator(".kj-command-item[data-active]")).toHaveCount(1);
  await expect(page.locator(".kj-command-item[data-active]")).toContainText("Show Commit Graph");
  await page.keyboard.press("Enter");
  // Enter must first CLOSE the palette (the command ran); only then does the
  // dock mount. Splitting the two makes a failure say which half broke.
  await expect(page.locator("app-command-palette")).toHaveCount(0);
  await expect(page.locator("app-tool-window")).toHaveCount(1);
  await expect(page.locator("app-commit-graph-panel")).toHaveCount(1);
});

test("graph panel: real scope, filter chrome, and the branch context row", async ({ page }) => {
  await openSeeded(page);
  const panel = page.locator("app-commit-graph-panel");

  // scoped to the seeded worktree: filter row renders; commits fetch rejects
  // (no backend) → honest empty state, never fabricated rows
  await expect(panel.locator(`input[placeholder="Filter by message or sha…"]`)).toBeVisible();
  await expect(panel).toContainText("no commits on this branch yet");
  // the selection model is N commits now, not a fixed pair
  await expect(panel).toContainText("click, shift-click a run, ctrl-click to add");

  // the dead disabled "path…" input is gone; the row it made way for names the
  // branch this graph IS and offers the two ops that refresh it
  await expect(panel.locator(`input[placeholder="path…"]`)).toHaveCount(0);
  // the dock scope follows the focused agent; with no agent tab open it resolves
  // to the project's MAIN checkout, so the context row names that branch
  await expect(panel).toContainText("main");
  await expect(panel.getByRole("button", { name: "Fetch" })).toBeVisible();
  await expect(panel.getByRole("button", { name: "Update" })).toBeVisible();

  // the scope cluster shows the seeded project + worktree — <orr-select> is a
  // kouji <kj-select> now, so the trigger LABEL is what's assertable (not a value)
  const dock = page.locator("app-tool-window");
  await expect(dock.getByTitle("Project the panels read from")).toContainText("e2e-proj");
  await expect(dock.getByTitle("Worktree the panel reads from")).toContainText("e2e-tw");
});

test("branches panel: live A3.2 chrome with honest no-backend states", async ({ page }) => {
  await openSeeded(page);
  await page.locator("app-tool-window").getByRole("tab", { name: "Branches" }).click();
  const panel = page.locator("app-branches-panel");

  // the scope select leads with the MAIN checkout now — pick the seeded agent
  // worktree, since checkout/merge row ops need an agent target
  await page.locator("app-tool-window kj-tabs orr-select").last().locator(".kj-select-trigger").click();
  await page.getByRole("option", { name: "e2e-tw", exact: true }).click();

  // REAL data: detected project branches + the seeded worktree branch
  // (backend absent → the native detail load fails, names fall back)
  await expect(panel).toContainText("Branches · e2e-proj");
  await expect(panel).toContainText("main");
  await expect(panel).toContainText("dev");
  // the dock scope follows the focused agent; with no agent tab open it resolves
  // to the project's MAIN checkout, so the context row names that branch
  await expect(panel).toContainText("main");
  // the scoped worktree's branch is HEAD
  await expect(panel.locator("kj-badge", { hasText: "HEAD" })).toHaveCount(1);

  // remotes column: backend rejected → honest empty state, no fake remotes
  await expect(panel).toContainText("Remotes");
  await expect(panel).toContainText("no remotes configured");

  // the create form is a MODE now: no permanent input row until you ask for one
  await expect(panel.locator(`input[placeholder="new branch name…"]`)).toHaveCount(0);
  await panel.getByRole("button", { name: "New branch" }).first().click();
  const create = panel.getByRole("button", { name: "Create" });
  await expect(create).toBeDisabled();
  await panel.locator(`input[placeholder="new branch name…"]`).fill("feat-e2e");
  await expect(create).toBeEnabled();
  await panel.getByRole("button", { name: "Cancel" }).first().click();
  await expect(panel.locator(`input[placeholder="new branch name…"]`)).toHaveCount(0);

  // row ops are ICON-ONLY now — reachable only by their accessible name
  const checkout = panel.getByRole("button", { name: "Checkout" }).first();
  await expect(checkout).toBeEnabled();
  await expect(panel.getByRole("button", { name: "Update" }).first()).toBeEnabled();
  await expect(panel.getByRole("button", { name: "Upstream" }).first()).toBeVisible();
  await expect(panel.getByRole("button", { name: "Rename" }).first()).toBeVisible();
  // Delete opens a <kj-confirm-popup> — its content is portalled out of the
  // panel, so the confirm chrome is asserted at page scope
  await panel.getByRole("button", { name: "Delete" }).first().click();
  // every row owns a (closed) popup, so match the OPEN one, not the first
  await expect(page.locator("kj-confirm-popup-message:visible")).toHaveText(/delete .+\?/);
  await page.getByRole("button", { name: "Cancel" }).first().click();
});

test("local history panel: live B4.4 chrome with an honest empty timeline", async ({ page }) => {
  await openSeeded(page);
  await page.locator("app-tool-window").getByRole("tab", { name: "Local History" }).click();
  const panel = page.locator("app-local-history-panel");

  // backend absent → the timeline load fails to an honest empty state
  await expect(panel).toContainText("Snapshots");
  await expect(panel).toContainText("no snapshots yet");
  await expect(panel).toContainText("captured automatically");

  // revert needs a selected snapshot — disabled with none
  await expect(panel.getByRole("button", { name: "Revert to this point" })).toBeDisabled();
});

test("the close affordance hides the dock", async ({ page }) => {
  await openSeeded(page);
  await page.locator("app-tool-window").getByTitle("Hide tool window").click();
  await expect(page.locator("app-tool-window")).toHaveCount(0);
});

test("Git Graph left the status bar: Ctrl+G toggles the dock instead", async ({ page }) => {
  await ready(page);
  const bar = page.locator("app-status-bar");
  // T00: no dock triggers in the footer any more — Git Graph moved to Ctrl+G
  // (and the graph strip's "expand graph"); the other panels stay a tab-switch
  // away once the dock is open
  await expect(bar).toBeVisible();
  await expect(bar.getByRole("button", { name: "Git Graph" })).toHaveCount(0);
  await expect(bar.getByRole("button", { name: "Branches" })).toHaveCount(0);
  const dock = page.locator("app-tool-window");
  await expect(dock).toHaveCount(0);
  await page.keyboard.press("Control+G");
  await expect(dock).toHaveCount(1);
  await expect(dock.getByRole("tab", { name: "Git Graph" })).toHaveAttribute("aria-selected", "true");
  // second press = IntelliJ toggle semantics — hides the dock
  await page.keyboard.press("Control+G");
  await expect(dock).toHaveCount(0);
});
