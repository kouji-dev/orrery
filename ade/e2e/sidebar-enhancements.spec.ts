import { expect, Page, test } from "@playwright/test";

/**
 * E2E for IDE mode's sidebar (design App-00, the `ide` start):
 *   - agents grouped Running / Not running, or one group per repository
 *   - group headers fold, with counts
 *   - a find toggle opens the filter; the filter reads name, task and repository
 *   - the menu: Add a repository…, Group by repository, Show archived
 *   - archive a stopped agent from its row; the footer shows / hides the archive
 *   - the empty states, and the top-bar toggle that hides the whole sidebar
 *
 * Backend-free: projects/agents are seeded straight into their stores.
 */

const seedProject = (id: string, name: string) => `(() => {
  const bar = window.ng.getComponent(document.querySelector("app-top-bar"));
  bar.projects["projectsStore"]["store"].upsert({
    id: "${id}", name: "${name}", path: "C:/e2e/${name}", icon: "box", color: "#22d3ee",
    folderExists: true, hasGit: true, branch: "main",
  });
})()`;

const seedAgent = (projectId: string, id: string, name: string, task = "", status = "idle") => `(() => {
  const bar = window.ng.getComponent(document.querySelector("app-top-bar"));
  bar.agentActions["agentsStore"]["store"].upsert({
    id: "${id}", projectId: "${projectId}", tool: "claude", model: "m", name: "${name}",
    task: "${task}", status: "${status}", branch: "agent/${name}", worktree: "C:/wt/${name}", base: "main",
    commits: 0, elapsed: 0, progress: 0, pending: [],
  });
})()`;

/** Two repositories: "orrery" (alpha running, beta idle) and "kouji" (gamma idle). */
async function boot(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
  await page.evaluate(seedProject("p-orrery", "orrery"));
  await page.evaluate(seedProject("p-kouji", "kouji"));
  await page.evaluate(seedAgent("p-orrery", "e2e-sbe1", "alpha", "wire the sidebar", "running"));
  await page.evaluate(seedAgent("p-orrery", "e2e-sbe2", "beta", "ship the release"));
  await page.evaluate(seedAgent("p-kouji", "e2e-sbe3", "gamma", "port to orrery"));
}

const sb = (page: Page) => page.locator("app-sidebar");
const groups = (page: Page) => sb(page).locator(".sb-grp");
const rows = (page: Page) => sb(page).locator("app-agent-row");
const filter = (page: Page) => sb(page).getByRole("textbox", { name: "Filter agents" });
const menuItem = (page: Page, name: string) => sb(page).getByRole("menuitemcheckbox", { name });

test("agents group into Running and Not running, with counts; a header folds its rows", async ({ page }) => {
  await boot(page);
  await expect(groups(page)).toHaveText([/Running\s*1/, /Not running\s*2/]);
  await expect(rows(page)).toHaveCount(3);
  // line 2 names the repository
  await expect(rows(page).filter({ hasText: "gamma" })).toContainText("kouji");

  await groups(page).filter({ hasText: "Not running" }).click();
  await expect(groups(page).nth(1)).toHaveAttribute("aria-expanded", "false");
  await expect(rows(page)).toHaveCount(1);
  await groups(page).filter({ hasText: "Not running" }).click();
  await expect(rows(page)).toHaveCount(3);
});

test("Group by repository: one group per repository, line 2 names the branch; it persists", async ({ page }) => {
  await boot(page);
  await sb(page).getByRole("button", { name: "More" }).click();
  await menuItem(page, "Group by repository").click();
  // busiest repository first
  await expect(groups(page)).toHaveText([/orrery\s*2/, /kouji\s*1/]);
  await expect(rows(page).filter({ hasText: "beta" })).toContainText("beta");
  expect(await page.evaluate(`window.ng.getComponent(document.querySelector("app-sidebar")).ui.sidebarByRepo()`)).toBe(true);

  await sb(page).getByRole("button", { name: "More" }).click();
  await expect(menuItem(page, "Group by repository")).toHaveAttribute("aria-checked", "true");
});

test("the find toggle opens the filter; it matches name, task and repository", async ({ page }) => {
  await boot(page);
  await expect(filter(page)).toHaveCount(0);
  await sb(page).getByRole("button", { name: "Filter agents" }).click();
  await expect(filter(page)).toBeFocused();

  await filter(page).fill("release");
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page)).toContainText("beta");

  // a repository's name keeps all of its agents (gamma's task names orrery too)
  await filter(page).fill("orrery");
  await expect(rows(page)).toHaveCount(3);

  await filter(page).fill("zzzz");
  await expect(sb(page)).toContainText("No agent matches the filter.");

  // closing the find clears it
  await sb(page).getByRole("button", { name: "Filter agents" }).click();
  await expect(rows(page)).toHaveCount(3);
});

test("a stopped agent archives from its row; the footer shows and restores it", async ({ page }) => {
  await boot(page);
  await expect(sb(page).locator(".sb-foot")).toHaveText(/No archived agents/);
  // a running agent offers no archive
  await expect(rows(page).filter({ hasText: "alpha" }).getByRole("button", { name: "Archive" })).toHaveCount(0);

  const beta = rows(page).filter({ hasText: "beta" });
  await beta.hover();
  await beta.getByRole("button", { name: "Archive" }).click();
  await expect(rows(page)).toHaveCount(2);
  await expect(sb(page).locator(".sb-foot")).toHaveText(/1 archived/);

  await sb(page).locator(".sb-foot").click();
  await expect(groups(page).last()).toHaveText(/Archived\s*1/);
  await rows(page).filter({ hasText: "beta" }).getByRole("button", { name: "Restore" }).click();
  await expect(sb(page).locator(".sb-foot")).toHaveText(/Hide archived/);
  await expect(groups(page)).toHaveText([/Running\s*1/, /Not running\s*2/]);
});

test("no agents at all: the empty state says how to spawn one", async ({ page }) => {
  await page.goto("/");
  await page.waitForSelector("app-sidebar");
  await expect(sb(page)).toContainText("Nothing running. Spawn an agent with +.");
});

test("the menu's Add a repository… opens the add dialog", async ({ page }) => {
  await boot(page);
  await sb(page).getByRole("button", { name: "More" }).click();
  await sb(page).getByRole("menuitem", { name: "Add a repository…" }).click();
  await expect(sb(page).getByRole("menu")).toHaveCount(0);
  expect(await page.evaluate(`window.ng.getComponent(document.querySelector("app-sidebar")).ui.addingProject()`)).toBe(true);
});

test("the top-bar toggle hides the whole sidebar and brings it back", async ({ page }) => {
  await boot(page);
  await page.getByRole("button", { name: "Hide the sidebar" }).click();
  await expect(sb(page)).toHaveCount(0);
  await page.getByRole("button", { name: "Show the sidebar" }).click();
  await expect(rows(page)).toHaveCount(3);
});
