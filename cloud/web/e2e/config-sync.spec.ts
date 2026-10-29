import { expect, test } from "@playwright/test";

import { type HistoryRow, defaultState, mockCloud } from "./mock-api";

/**
 * Platform decision 0022 / plan 14 step 4: configuration syncs on its own, last write wins.
 * The web shows who changed which key, from where and what it was, with Restore (no more
 * Sync to Cloud / Use Cloud's), and the join screen says joining sends the machine's config.
 */

const now = () => Math.floor(Date.now() / 1000);
const row = (r: Partial<HistoryRow> & { id: string; key: string }): HistoryRow => ({
  layer: "machine", machine_id: "m-desk", prev_shown: null, new_shown: null, secret: false, origin: "hand", by_machine_id: "m-desk", by_client: null, at: now() - 30, ...r,
});

test("machine page: history says who, where and what it was; Restore writes the previous value back", async ({ page }) => {
  const st = await mockCloud(page, {
    history: [
      row({ id: "h-2", key: "providers.default", prev_shown: "anthropic", new_shown: "gemini" }),
      row({ id: "h-1", key: "providers.anthropic.apiKey", prev_shown: null, new_shown: "••••9z9z", secret: true, origin: "join" }),
    ],
  });
  await page.goto("/machines/m-desk");
  const hist = page.getByRole("complementary", { name: "Machine details" }).getByLabel("Config history");
  const first = hist.locator('[data-key="providers.default"]');
  await expect(first).toContainText("anthropic → gemini");
  await expect(first).toContainText("narut-desktop, by hand");
  // A secret stays masked; a join says so.
  await expect(hist.locator('[data-key="providers.anthropic.apiKey"]')).toContainText("not set → ••••9z9z");
  await expect(hist.locator('[data-key="providers.anthropic.apiKey"]')).toContainText("when it joined");

  await first.getByRole("button", { name: "Restore providers.default" }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/config/history/h-2/restore", body: null });
  await expect(page.locator(".cw-toast", { hasText: "providers.default restored" })).toBeVisible();
  // A new row, origin restore, newest first.
  await expect(hist.locator('[data-key="providers.default"]').first()).toContainText("gemini → anthropic");
  await expect(hist.locator('[data-key="providers.default"]').first()).toContainText("restored");
  expect(st.csrfRefused).toBe(0);
});

test("no Sync to Cloud / Use Cloud's rows, whatever an older node still reports", async ({ page }) => {
  await mockCloud(page, {
    changes: { "m-desk": [{ key: "providers.default", kind: "changed", shown: "gemini", secret: false, origin: "hand", cloud: "anthropic", seen_at: now() }] },
  });
  await page.goto("/machines/m-desk");
  await expect(page.getByRole("complementary", { name: "Machine details" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Sync to Cloud" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Use Cloud's" })).toHaveCount(0);
  await page.goto("/extensions?machine=m-desk&tab=agents");
  await expect(page.locator(".lc-banner")).toHaveCount(0);
});

test("Agent defaults: the account's history, not a machine's", async ({ page }) => {
  await mockCloud(page, {
    history: [
      row({ id: "h-a", key: "providers.default", layer: "account", machine_id: null, by_machine_id: null, by_client: "web", prev_shown: "openai", new_shown: "anthropic", origin: "web" }),
      row({ id: "h-m", key: "agents.reviewer.model", prev_shown: "a", new_shown: "b" }),
    ],
  });
  await page.goto("/extensions?machine=__user__&tab=agents");
  const hist = page.locator("cw-config-history");
  await expect(hist.locator('[data-key="providers.default"]')).toContainText("openai → anthropic");
  await expect(hist.locator('[data-key="providers.default"]')).toContainText("the web");
  await expect(hist.locator('[data-key="agents.reviewer.model"]')).toHaveCount(0);
});

test("a config event refreshes the history without a reload", async ({ page }) => {
  const st = await mockCloud(page, { history: [] });
  await page.goto("/machines/m-desk");
  const hist = page.getByRole("complementary", { name: "Machine details" }).getByLabel("Config history");
  await expect(hist).toContainText("No changes yet.");
  st.history.unshift(row({ id: "h-new", key: "permissions.commit", prev_shown: "ask", new_shown: "allow" }));
  st.events.push({ id: 1, kind: "config", data: { keys: ["permissions.commit"], machine_id: "m-desk", version: 1 } });
  await expect(hist.locator('[data-key="permissions.commit"]')).toBeVisible({ timeout: 5_000 });
});

test("join screen: joining sends this machine's configuration, keys included; take over is a tick", async ({ page }) => {
  const st = await mockCloud(page, { takeOver: { machine_id: "m-build", machine_name: "build-box" } });
  await page.goto("/pair?code=ABCD-EFGH");
  await expect(page.getByText("Joining sends this machine's configuration to Orrery Cloud, keys included.")).toBeVisible();
  await expect(page.getByText("Replace build-box")).toBeVisible();
  await page.locator(".pair-takeover kj-checkbox").click();
  await page.getByRole("button", { name: "Approve" }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/pair/approve", body: { user_code: "ABCD-EFGH", take_over: true } });
});

test("join screen without an offer: no tick, a plain approve", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/pair?code=ABCD-EFGH");
  await expect(page.getByText("Replace ")).toHaveCount(0);
  await page.getByRole("button", { name: "Approve" }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/pair/approve", body: { user_code: "ABCD-EFGH" } });
});

test("a machine with no provider is still said before a session", async ({ page }) => {
  const base = defaultState();
  const user = base.user.filter((k) => !k.key.startsWith("providers."));
  const machines = base.machines.map((m) => (m["id"] === "m-cloud1" ? { ...m, provider: "ollama" } : m));
  await mockCloud(page, { user, machines });
  await page.goto("/machines");
  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await dialog.getByRole("radio", { name: /narut-desktop/ }).click();
  await expect(dialog.locator(".ns-noprov")).toContainText("narut-desktop has no provider yet.");
});
