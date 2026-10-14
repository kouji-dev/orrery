import { expect, Page, test } from "@playwright/test";

/**
 * E2E for the Backlog "New ticket" dialog (T00 `dlgTicket`): Title, Notes,
 * Project; Cancel / Create ticket — and for the top bar's "Hide to tray" cell.
 * Backend-free: the project is seeded straight into the store, and the dialog's
 * create call is stubbed on TicketsStore.
 */

const seedProject = `(() => {
  const bar = window.ng.getComponent(document.querySelector("app-top-bar"));
  bar.projects["projectsStore"]["store"].upsert({
    id: "p-nt", name: "nt-proj", path: "C:/nt", icon: "box", color: "#22d3ee",
    folderExists: true, hasGit: true, branch: "main",
  });
})()`;

const ui = (expr: string) =>
  `window.ng.getComponent(document.querySelector("app-top-bar")).ui${expr}`;

async function boot(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
  await page.evaluate(seedProject);
  await page.evaluate(ui(`.openBacklog()`));
  await page.waitForSelector("app-backlog");
}

test("Backlog's New ticket opens the dialog, not a draft tab", async ({ page }) => {
  await boot(page);
  await page.locator("app-backlog").getByRole("button", { name: /New ticket/ }).first().click();

  const dlg = page.locator("app-new-ticket-modal");
  await expect(dlg).toBeVisible();
  await expect(dlg.locator(".o-dialog__title")).toHaveText("New ticket");
  await expect(dlg.locator(".o-label")).toHaveText(["Title", "Notes", "Project"]);
  await expect(dlg.getByRole("button", { name: "Cancel" })).toBeVisible();
  await expect(page.locator("app-ticket-page")).toHaveCount(0);
});

test("Create ticket stays off until there is a title; Cancel closes", async ({ page }) => {
  await boot(page);
  await page.locator("app-backlog").getByRole("button", { name: /New ticket/ }).first().click();
  const dlg = page.locator("app-new-ticket-modal");
  const create = dlg.getByRole("button", { name: "Create ticket" });
  await expect(create).toBeDisabled();
  await dlg.getByLabel("Title").fill("Fix the fetch race");
  await expect(create).toBeEnabled();
  await dlg.getByRole("button", { name: "Cancel" }).click();
  await expect(dlg).toHaveCount(0);
});

test("Create ticket sends title, notes and project", async ({ page }) => {
  await boot(page);
  await page.evaluate(`(() => {
    const bl = window.ng.getComponent(document.querySelector("app-backlog"));
    window.__created = [];
    bl.tickets.create = async (req) => { window.__created.push(req); return { id: "t-new", ...req }; };
  })()`);
  await page.locator("app-backlog").getByRole("button", { name: /New ticket/ }).first().click();
  const dlg = page.locator("app-new-ticket-modal");
  await dlg.getByLabel("Title").fill("Fix the fetch race");
  await dlg.getByLabel("Notes").fill("double charge on replay");
  await dlg.getByRole("button", { name: "Create ticket" }).click();
  await expect(dlg).toHaveCount(0);
  const created = await page.evaluate(`window.__created`);
  expect(created).toEqual([{ title: "Fix the fetch race", notes: "double charge on replay", projectId: "p-nt" }]);
});

test("Hide to tray is the first window-control cell", async ({ page }) => {
  await boot(page);
  const cells = page.locator("app-window-controls button");
  await expect(cells.first()).toHaveAttribute("aria-label", "Hide to tray");
  await expect(cells).toHaveCount(4);
});
