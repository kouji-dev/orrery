import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

// "Install from a source" (plan 03): the selected machine's node runs
// `orrery install <source>`; the page follows the command to its end.

test("Install from a source runs on the machine: progress, then the new row in its list", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/extensions?machine=m-desk");
  const list = page.getByRole("region", { name: "Extensions" });
  await expect(list.locator(".ext-row", { hasText: "git" }).first()).toBeVisible();
  await expect(list.locator(".ext-row", { hasText: "buildgraph" })).toHaveCount(0);

  // The list's main action is primary.
  const open = page.getByRole("button", { name: "Install from a source" });
  await expect(open).toHaveAttribute("data-variant", "default");
  await open.click();
  const panel = page.getByRole("group", { name: "Install from a source" });
  const source = panel.getByLabel(/Source on narut-desktop/);
  await expect(source).toBeFocused();
  const go = panel.getByRole("button", { name: "Install on narut-desktop" });
  await expect(go).toBeDisabled();
  await source.fill("./ext/buildgraph");
  await go.click();

  // Waiting, then the node's output as it comes, then done.
  expect(st.writes).toContainEqual({ method: "POST", path: "/machines/m-desk/extensions/install", body: { source: "./ext/buildgraph" } });
  await expect(panel.getByRole("status")).toContainText(/Waiting for narut-desktop|Installing on narut-desktop/);
  await expect(panel.getByRole("log", { name: "Install output" })).toContainText("orrery install ./ext/buildgraph");
  await expect(panel.getByRole("status")).toContainText("Installed on narut-desktop", { timeout: 10_000 });
  const log = panel.getByRole("log", { name: "Install output" });
  await expect(log).toContainText("installed buildgraph 1.2.0 into the user layer");
  // Nothing granted from here: the denial and how to grant it are shown.
  await expect(log).toContainText("denied by default");
  await expect(page.locator(".cw-toast", { hasText: "Installed on narut-desktop" })).toBeVisible();
  // The machine's list shows it; no config key was written (an install is a package, not a key).
  await expect(list.locator(".ext-row", { hasText: "buildgraph" })).toContainText("1.2.0");
  expect(st.writes.filter((w) => w.path.includes("/config"))).toEqual([]);
});

test("Install from a source: the node's error is shown, and the person can try again", async ({ page }) => {
  await mockCloud(page);
  await page.goto("/extensions?machine=m-desk");
  await page.getByRole("button", { name: "Install from a source" }).click();
  const panel = page.getByRole("group", { name: "Install from a source" });
  await panel.getByLabel(/Source on/).fill("./missing-ext");
  await panel.getByRole("button", { name: "Install on narut-desktop" }).click();
  await expect(panel.getByRole("status")).toContainText("The install failed on narut-desktop", { timeout: 10_000 });
  await expect(panel.getByRole("alert")).toContainText("no such file or directory");
  await expect(panel.getByRole("alert")).toContainText("check the path on the machine");
  // The field is usable again.
  await expect(panel.getByLabel(/Source on/)).toBeEnabled();
  await expect(panel.getByRole("button", { name: "Install on narut-desktop" })).toBeEnabled();
});

test("Install from a source: off with the reason for an offline machine and for the user layer", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/extensions?machine=m-build");
  const open = page.getByRole("button", { name: "Install from a source" });
  await expect(open).toBeDisabled();
  await expect(page.getByRole("note")).toContainText("build-box is offline: start `orrery node` on it to install from here.");

  await page.goto("/extensions?machine=__user__");
  await expect(page.getByRole("button", { name: "Install from a source" })).toBeDisabled();
  await expect(page.getByRole("note")).toContainText("An install runs on one machine: pick it above.");
  expect(st.writes.filter((w) => w.path.includes("/extensions/install"))).toEqual([]);
});

test("Install from a source: a machine gone offline since the page loaded says so", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/extensions?machine=m-desk");
  await page.getByRole("button", { name: "Install from a source" }).click();
  st.machines.find((m) => m["id"] === "m-desk")!["presence"] = "offline";
  const panel = page.getByRole("group", { name: "Install from a source" });
  await panel.getByLabel(/Source on/).fill("buildgraph");
  await panel.getByRole("button", { name: "Install on narut-desktop" }).click();
  await expect(panel.getByRole("alert")).toContainText("that machine is offline");
});
