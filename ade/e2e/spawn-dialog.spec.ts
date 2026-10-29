import { expect, Page, test } from "@playwright/test";

/**
 * E2E for the Spawn agent dialog's controls.
 *
 * Four regressions land here, and each needs the REAL control running — a
 * kouji listbox portalled to the overlay container, styled by the real
 * stylesheet. None of it is reachable from vitest, where the modal's signal
 * inputs are inert under JIT:
 *
 *   1. Project printed its raw id (a uuid) instead of the project name.
 *   2. Source branch grew to the whole viewport instead of scrolling inside
 *      its own panel.
 *   3. Ticket was still a native <select> while its neighbours were kouji.
 *   4. The Agent picker rendered four button ROWS, not four square tiles.
 */

const bar = (expr: string) =>
  `window.ng.getComponent(document.querySelector("app-top-bar"))${expr}`;

/** A project with a long branch list — the case that overflowed the listbox. */
const BRANCHES = Array.from({ length: 40 }, (_, i) => `feat/branch-${i + 1}`);

const seed = `(() => {
  const b = window.ng.getComponent(document.querySelector("app-top-bar"));
  b.projects["projectsStore"]["store"].upsert({
    id: "7f3a91c4-2b5e-4d18-9a06-c1e8f4b7d302",
    name: "payments-service",
    path: "/home/me/code/payments-service",
    icon: "folder", color: "#6ea8fe",
    folderExists: true, hasGit: true,
    defaultBranch: "main",
    branches: ${JSON.stringify(["main", ...BRANCHES])},
    head: "abc1234",
  });
  b.tickets["store"].upsert({
    id: "tk-1", title: "Fix the login bug", notes: "", status: "todo",
    projectId: "7f3a91c4-2b5e-4d18-9a06-c1e8f4b7d302", agentId: null,
  });
  b.tickets["store"].upsert({
    id: "tk-2", title: "Refactor auth module", notes: "", status: "inprogress",
    projectId: "7f3a91c4-2b5e-4d18-9a06-c1e8f4b7d302", agentId: null,
  });
})()`;

async function openSpawn(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
  await page.evaluate(seed);
  await page.evaluate(bar(`.ui.openSpawn(null)`));
  await page.waitForSelector("app-spawn-modal", { state: "attached" });
  // orr-dialog-shell titles the dialog with a span (.o-dialog__title), not a heading
  await expect(page.getByRole("dialog", { name: "Spawn agent" }).locator(".o-dialog__title")).toHaveText("Spawn agent");
  await expect(page.locator("app-spawn-modal .o-dialog__title")).toBeVisible();
}

/** The four pickers in template order: project, branch, ticket, model. */
const picker = (page: Page, i: number) =>
  page.locator("app-spawn-modal orr-select").nth(i).locator(".kj-select-trigger");

/** kouji portals the open listbox out of the modal, to the overlay container.
 *  Every picker keeps a panel mounted there, so match only the OPEN one. */
const panel = (page: Page) =>
  page.locator('.kj-overlay-container .kj-select-content[data-state="open"]');

test("Project shows the project NAME, not its id", async ({ page }) => {
  await openSpawn(page);
  const trigger = picker(page, 0);
  await expect(trigger).toHaveText(/payments-service/);
  await expect(trigger).not.toHaveText(/7f3a91c4/);

  // and the same holds after picking from the list, not just on first paint
  await trigger.click();
  await panel(page).getByRole("option", { name: "payments-service" }).click();
  await expect(trigger).toHaveText(/payments-service/);
});

test("Source branch scrolls inside its panel instead of filling the viewport", async ({ page }) => {
  await openSpawn(page);
  await picker(page, 1).click();
  const list = panel(page);
  await expect(list).toBeVisible();

  const box = await list.evaluate((el) => ({
    max: getComputedStyle(el).maxHeight,
    client: el.clientHeight,
    scroll: el.scrollHeight,
    viewport: window.innerHeight,
  }));
  // a real cap, not `100%` of the overlay container
  expect(box.max).not.toBe("100%");
  expect(parseFloat(box.max)).toBeGreaterThan(0);
  // 41 branches do not fit in it — the panel scrolls, the page does not grow
  expect(box.scroll).toBeGreaterThan(box.client);
  expect(box.client).toBeLessThan(box.viewport / 2);
});

test("a long source-branch name stays on one line with an ellipsis, and the dialog keeps its width", async ({ page }) => {
  await openSpawn(page);
  const long = "feat/" + "a-very-long-branch-name-segment-".repeat(4) + "end";
  // seed the long branch and select it through the store, like a real click would
  await page.evaluate(`(() => {
    const b = window.ng.getComponent(document.querySelector("app-top-bar"));
    const store = b.projects["projectsStore"]["store"];
    const p = store.all().find((x) => x.name === "payments-service");
    store.upsert({ ...p, branches: [...p.branches, ${JSON.stringify(long)}] });
    window.ng.getComponent(document.querySelector("app-spawn-modal")).branch.set(${JSON.stringify(long)});
  })()`);
  const trigger = picker(page, 1);
  await expect(trigger).toContainText("a-very-long-branch-name-segment");
  const geom = await trigger.evaluate((el) => {
    const label = el.querySelector(".kj-select-trigger-label")!;
    const cs = getComputedStyle(label);
    const dialog = el.closest(".o-dialog")!.getBoundingClientRect();
    return {
      overflow: cs.textOverflow,
      wrap: cs.whiteSpace,
      clipped: label.scrollWidth > label.clientWidth,
      height: el.getBoundingClientRect().height,
      dialogW: dialog.width,
      lineH: parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.4,
    };
  });
  expect(geom.overflow).toBe("ellipsis");
  expect(geom.wrap).toBe("nowrap");
  expect(geom.clipped).toBe(true);
  // one line: the trigger is nowhere near two lines tall
  expect(geom.height).toBeLessThan(geom.lineH * 2);
  // the card did not stretch past its fixed width (640px on the density ramp, T00 Spawn agent)
  expect(geom.dialogW).toBeLessThanOrEqual(660);
});

test("Ticket is the same kouji picker as Model, with its status groups intact", async ({ page }) => {
  await openSpawn(page);
  // the native <select> it used to be is gone
  await expect(page.locator("app-spawn-modal select")).toHaveCount(0);

  const trigger = picker(page, 2);
  await expect(trigger).toHaveText(/None — start from scratch/);
  await trigger.click();

  const list = panel(page);
  await expect(list.getByText("To do", { exact: true })).toBeVisible();
  await expect(list.getByText("In progress", { exact: true })).toBeVisible();
  // the group headings are labels, not selectable rows
  await expect(list.getByRole("option")).toHaveCount(3);

  await list.getByRole("option", { name: "Fix the login bug" }).click();
  await expect(trigger).toHaveText(/Fix the login bug/);
  // linking a ticket prefills the worktree name
  await expect(page.locator(`app-spawn-modal input[placeholder="e.g. fix-login-bug"]`)).toHaveValue(
    "fix-the-login-bug",
  );
});

test("the header opens with the shared tinted icon square, a close button, and no worktree chip", async ({ page }) => {
  await openSpawn(page);
  const head = page.locator("app-spawn-modal .o-dialog__head");
  // orr-dialog-shell's .o-dialog__ico — the tinted square every dialog leads with
  await expect(head.locator(".o-dialog__ico")).toBeVisible();
  await expect(head.locator(".o-dialog__ico orr-icon")).toBeVisible();
  // the square is actually PAINTED (ground + inset ring), not a bare glyph
  const painted = await head.locator(".o-dialog__ico").evaluate((el) => {
    const s = getComputedStyle(el);
    return { bg: s.backgroundColor, ring: s.boxShadow };
  });
  expect(painted.bg).not.toBe("rgba(0, 0, 0, 0)");
  expect(painted.ring).not.toBe("none");
  // × far right of the head
  await expect(head.locator(".o-dialog__close")).toBeVisible();
  await expect(head.locator("kj-badge")).toHaveCount(0);
  await expect(page.locator("app-spawn-modal")).not.toContainText("new git worktree + branch");
});

test("the Initial prompt types at the same size as the Name field", async ({ page }) => {
  await openSpawn(page);
  const size = (sel: string) =>
    page.locator(sel).evaluate((el) => getComputedStyle(el).fontSize);
  const prompt = await size("app-spawn-modal .spawn-textarea textarea");
  expect(prompt).toBe(await size(`app-spawn-modal input[placeholder="e.g. fix-login-bug"]`));
  // …and both sit on the app's ramp, not on kouji's rem scale. ::placeholder
  // only recolours in kouji, so it inherits this size rather than needing a
  // check of its own.
  const baseline = await page.evaluate(
    `getComputedStyle(document.documentElement).getPropertyValue("--fs-body").trim()`,
  );
  expect(parseFloat(prompt)).toBeCloseTo(parseFloat(baseline as string), 1);
});

/** Agents in the picker (data.ts AGENT_TOOLS): claude, codex, gemini, cursor, pi.
 *  The picker must show one tile per agent, all on a single row — the count is
 *  named once here so adding an agent updates both assertions together. */
const TOOL_COUNT = 5;

test("Agent picker renders one equal tile per agent, badge beside the name (T00)", async ({ page }) => {
  await openSpawn(page);
  const tiles = page.locator("app-spawn-modal .spawn-tools .tool-tile");
  await expect(tiles).toHaveCount(TOOL_COUNT);

  const first = tiles.first();
  await expect(first).toHaveCSS("flex-direction", "row");

  const geom = await tiles.evaluateAll((els) =>
    els.map((el) => {
      const badge = el.querySelector("orr-tool-badge")!.getBoundingClientRect();
      const label = el.querySelector(".tn")!.getBoundingClientRect();
      const box = el.getBoundingClientRect();
      return { w: Math.round(box.width), h: Math.round(box.height), badge: badge.right, label: label.left };
    }),
  );
  for (const t of geom) {
    // side by side: the glyph, then the name
    expect(t.badge).toBeLessThanOrEqual(t.label + 1);
  }
  // one grid of equal cells — a "not found" tile must not grow taller
  expect(new Set(geom.map((t) => t.w)).size).toBe(1);
  expect(new Set(geom.map((t) => t.h)).size).toBe(1);
});

test("every agent tile stays on one row", async ({ page }) => {
  await openSpawn(page);
  const tops = await page
    .locator("app-spawn-modal .tool-tile")
    .evaluateAll((els) => els.map((el) => Math.round(el.getBoundingClientRect().top)));
  expect(tops).toHaveLength(TOOL_COUNT);
  expect(new Set(tops).size).toBe(1);
});

test("Reasoning effort marks the chosen level as selected", async ({ page }) => {
  await openSpawn(page);
  // pick Codex first so the tile picker driving the tray is covered too (the
  // per-model behaviour of the tray lives in model-catalog.spec.ts)
  await page.locator("app-spawn-modal .tool-tile", { hasText: "Codex" }).click();

  const tabs = page.locator("app-spawn-modal .spawn-seg");
  const chosen = () => tabs.locator('.o-seg__opt[aria-checked="true"]');

  // exactly one level is selected on open, and it is the prefilled effort
  await expect(chosen()).toHaveCount(1);
  const initial = await page.evaluate(
    `window.ng.getComponent(document.querySelector("app-spawn-modal")).effort()`,
  );
  await expect(chosen()).toHaveText(new RegExp(`^${initial}$`, "i"));

  // picking another level moves the selection AND paints it. As four outline
  // kj-buttons nothing was painted at all: kouji declares --kj-button-bg/-fg/
  // -border-color ON the inner .kj-button per [data-variant], which beats the
  // inherited value a host-level [style.--kj-button-*] sets.
  const next = tabs.locator('.o-seg__opt[aria-checked="false"]').first();
  const label = (await next.textContent())!.trim();
  await next.click();

  await expect(chosen()).toHaveCount(1);
  await expect(chosen()).toHaveText(new RegExp(`^${label}$`, "i"));
  expect(
    await page.evaluate(
      `window.ng.getComponent(document.querySelector("app-spawn-modal")).effort()`,
    ),
  ).toBe(label);
  await expect
    .poll(() => chosen().evaluate((el) => getComputedStyle(el).backgroundColor), { timeout: 3000 })
    .not.toBe("rgba(0, 0, 0, 0)");
});

test("opening the dialog kicks off a branch refresh", async ({ page }) => {
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
  await page.evaluate(seed);
  // spy the refresh path BEFORE the modal mounts — its constructor calls it
  await page.evaluate(
    bar(`.projects.refresh = () => { window.__refreshed = true; return Promise.resolve(); }`),
  );
  await page.evaluate(bar(`.ui.openSpawn(null)`));
  await page.waitForSelector("app-spawn-modal", { state: "attached" });
  expect(await page.evaluate(`window.__refreshed === true`)).toBe(true);
});

test("the refresh button re-reads branches and keeps a still-valid selection", async ({ page }) => {
  await openSpawn(page);
  const refresh = page.locator("app-spawn-modal").getByRole("button", { name: "Refresh branches from disk" });
  await expect(refresh).toBeVisible();
  await expect(refresh).toBeEnabled();

  // a branch appears on disk while the dialog is open: refresh() re-enriches
  // the project record (simulated by upserting the store, as project_list does)
  await page.evaluate(
    bar(`.projects.refresh = () => {
      const b = window.ng.getComponent(document.querySelector("app-top-bar"));
      const store = b.projects["projectsStore"]["store"];
      const p = store.all().find((x) => x.id === "7f3a91c4-2b5e-4d18-9a06-c1e8f4b7d302");
      store.upsert({ ...p, branches: [...p.branches, "feat/created-outside"] });
      return Promise.resolve();
    }`),
  );
  await refresh.click();

  // the selection survives (main still exists) and the new branch is offered
  const trigger = picker(page, 1);
  await expect(trigger).toHaveText(/main/);
  await trigger.click();
  await expect(panel(page).getByRole("option", { name: "feat/created-outside" })).toBeVisible();
});
