import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

/** The prototype's api-refactor session (CloudApp-00): two edited files, tools, a consent waiting. */
const SESSION: unknown[] = JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), "fixtures/api-refactor.frames.json"), "utf8"));
/** The same session still working, its consent not asked yet (the phone's working bar). */
const WORKING = SESSION.filter((f) => (f as { name?: string }).name !== "orrery.consent.request");

test.describe("desktop", () => {
  test("a file the node reads shows IDE mode's diff (Monaco); one it cannot keeps the transcript's", async ({ page }) => {
    await mockCloud(page, { streamFrames: SESSION, workspaceFiles: { "api/routes.rs": { base: "pub mod users;\n", now: "pub mod users;\npub mod sessions;\n" } } });
    await page.goto("/sessions/m-cloud1/api-refactor");
    const edits = page.locator('orrery-transcript-item[data-kind="edits"]');
    await edits.locator("button.file").filter({ has: page.locator(".fname", { hasText: /^api\/routes\.rs$/ }) }).click();
    const panel = page.locator("orr-changes-panel");
    await expect(panel.locator("orr-monaco-diff")).toBeVisible();
    await expect(panel.locator("orr-diff")).toHaveCount(0);
    // Really drawn: the language file gives the keywords a colour of their own, and the worker answers with the added line.
    const line = panel.locator("orr-monaco-diff .view-line", { hasText: "sessions" });
    await expect(line.locator("span[class*=mtk]").nth(1)).toBeVisible({ timeout: 15_000 });
    await expect(panel.locator("orr-monaco-diff .line-insert").first()).toBeVisible();
    await panel.locator('.o-tree__row[data-path="api/routes/users.rs"]').click();
    await expect(panel.locator("orr-diff")).toBeVisible();
  });

  test("open changes → the changes view: file list, a file's syntax diff on --well, back to the rail", async ({ page }) => {
    await mockCloud(page, { streamFrames: SESSION });
    await page.goto("/sessions/m-cloud1/api-refactor");
    const edits = page.locator('orrery-transcript-item[data-kind="edits"]');
    await expect(edits).toContainText("edited 2 files");
    await expect(page.getByRole("region", { name: "Permission request" }).getByRole("button", { name: "Always allow" })).toBeVisible();

    // "open changes →": the list, in place of the rail
    await edits.locator(".card-head").click();
    const panel = page.locator("orr-changes-panel");
    await expect(panel).toHaveAttribute("data-state", "column");
    await expect(panel.locator(".o-tree__row:not(.o-tree__dir)")).toHaveCount(2);
    await expect(page.locator("orrery-session-rail")).toHaveCount(0);

    // a file of the card: list + its diff, syntax-highlighted (Rust), no "Open file" (Cloud has no editor)
    await edits.locator("button.file").filter({ has: page.locator(".fname", { hasText: /^api\/routes\.rs$/ }) }).click();
    await expect(panel).toHaveAttribute("data-state", "expanded");
    await expect(panel.locator(".orr-cp__path")).toHaveText("api/routes.rs");
    const diff = panel.locator("orr-diff");
    await expect(diff).toHaveClass(/o-diff--syn/);
    await expect(diff.locator(".o-diff__line--add").first()).toBeVisible();
    await expect(panel.getByRole("button", { name: "Open file" })).toHaveCount(0);
    const ground = await diff.evaluate((el) => getComputedStyle(el).backgroundColor);
    const well = await page.evaluate(() => {
      const probe = document.createElement("div");
      probe.style.background = "var(--well)";
      document.body.appendChild(probe);
      const c = getComputedStyle(probe).backgroundColor;
      probe.remove();
      return c;
    });
    expect(ground).toBe(well);

    // collapse: the rail is back; a file there opens the view at that file
    await panel.getByRole("button", { name: "Collapse changes" }).click();
    const rail = page.locator("orrery-session-rail");
    await expect(rail).toBeVisible();
    // The rail's list is the review's (orr-filetree): Tree by default, Flat on the switch; one setting for both, kept on reload.
    const layout = rail.getByRole("tablist", { name: "File list layout" });
    await expect(rail.locator(".o-tree__dir").first()).toBeVisible();
    await layout.getByRole("tab", { name: /Flat/ }).click();
    await expect(rail.locator(".o-tree__dir")).toHaveCount(0);
    await rail.locator('.o-tree__row[data-path="api/routes/users.rs"]').click();
    await expect(page.locator("orr-changes-panel .orr-cp__path")).toHaveText("api/routes/users.rs");
    await expect(page.locator("orr-changes-panel .o-tree__dir")).toHaveCount(0);
    expect(await page.evaluate(() => localStorage.getItem("cw.fileListMode"))).toBe("flat");
  });

  test("per-message actions: Copy, Edit and resend, Retry", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await mockCloud(page, { streamFrames: SESSION });
    await page.goto("/sessions/m-cloud1/api-refactor");
    const user = page.locator('orrery-transcript-item[data-kind="user"]');
    await expect(user).toContainText("Split `api/routes.rs` by resource");
    await user.hover();
    await user.getByRole("button", { name: "Copy" }).click();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toContain("Split `api/routes.rs` by resource");
    await user.getByRole("button", { name: "Edit and resend" }).click();
    await expect(page.locator("kj-prompt-input textarea")).toHaveValue(/Split `api\/routes\.rs` by resource/);
    await expect(page.locator('orrery-transcript-item[data-kind="asst"]').first().getByRole("button", { name: "Retry" })).toBeAttached();
  });
});

test.describe("phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("composer: / opens the Commands sheet, a pick fills the composer; the working bar has Stop", async ({ page }) => {
    await mockCloud(page, { streamFrames: WORKING });
    await page.goto("/sessions/m-cloud1/api-refactor");
    const input = page.locator("kj-prompt-input.o-composer--tap textarea");
    await expect(input).toHaveAttribute("placeholder", /./);
    const bar = page.locator(".o-workbar");
    await expect(bar).toContainText("The agent is working");
    await expect(bar.getByRole("button", { name: /Stop/ })).toBeVisible();

    await page.getByRole("button", { name: "Commands" }).click();
    const sheet = page.locator("cw-commands-sheet");
    await expect(sheet).toContainText("Commands");
    await sheet.getByRole("listitem").filter({ hasText: "/model" }).click();
    await expect(sheet).toBeHidden();
    await expect(input).toHaveValue("/model ");
  });

  test("settings: the Theme switch fills the row at tap size", async ({ page }) => {
    await mockCloud(page);
    await page.goto("/settings");
    const seg = page.locator("orr-seg[label='Theme'] .kj-tabs");
    await expect(seg).toHaveClass(/seg-block/);
    const tab = seg.locator(".kj-tab").first();
    expect((await tab.boundingBox())!.height).toBeGreaterThanOrEqual(36);
  });
});
