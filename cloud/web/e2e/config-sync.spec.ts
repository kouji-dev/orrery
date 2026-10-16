import { expect, test } from "@playwright/test";

import { type Change, defaultState, mockCloud } from "./mock-api";

/**
 * Platform decision 0012 / plan 11: a joined machine's configuration syncs with Orrery Cloud
 * both ways. What a machine had when it joined is offered for import, a conflict is asked per
 * key, a hand edit is asked about, and a machine with no provider is said before a session.
 */

const now = () => Math.floor(Date.now() / 1000);
const change = (c: Partial<Change> & { key: string }): Change => ({ kind: "added", shown: null, secret: false, origin: "join", cloud: null, seen_at: now(), ...c });

test("join import: what a paired machine had is offered right after Add a machine; untick to skip", async ({ page }) => {
  const st = await mockCloud(page, {
    pairOnlineAfter: 2,
    changes: {
      "m-studio": [
        change({ key: "providers.anthropic.apiKey", shown: "••••7Q2c", secret: true }),
        change({ key: "providers.default", shown: "anthropic" }),
        change({ key: "agents.reviewer.model", shown: "anthropic/opus" }),
      ],
    },
  });
  await page.goto("/add");
  const card = page.getByRole("region", { name: "Connect a computer" });
  await card.getByLabel("Device code").fill("ABCD-EFGH");
  await card.getByRole("button", { name: "Approve" }).click();

  const found = card.getByRole("group", { name: "Found on studio-pc" });
  await expect(found).toBeVisible({ timeout: 15_000 });
  await expect(found).toContainText("not in Orrery Cloud yet");
  // Secrets masked; Cloud has none of them.
  const key = found.locator('[data-key="providers.anthropic.apiKey"]');
  await expect(key.locator('[data-side="machine"] .lc-v')).toHaveText("••••7Q2c");
  await expect(key.locator('[data-side="cloud"] .lc-v')).toHaveText("not set");
  await expect(found.getByRole("button", { name: "Upload 3 to Orrery Cloud" })).toBeVisible();

  // Untick one: it is left out, and stays to answer later.
  await found.locator('[data-key="agents.reviewer.model"] label').click();
  await expect(found).toContainText("1 unticked: studio-pc keeps its own");
  await found.getByRole("button", { name: "Upload 2 to Orrery Cloud" }).click();

  expect(st.writes).toContainEqual({
    method: "POST",
    path: "/machines/m-studio/changes/resolve",
    body: { upload: ["providers.anthropic.apiKey", "providers.default"], use_cloud: [] },
  });
  await expect(page.locator(".cw-toast", { hasText: "Answered · every machine gets it within seconds" })).toBeVisible();
  await expect(found.locator(".lc-row[data-key]")).toHaveCount(1);
  await expect(found.locator('[data-key="agents.reviewer.model"]')).toBeVisible();
  // Cloud's layer has them now; the secret sealed, never shown.
  expect(st.user.find((k) => k.key === "providers.default")?.value).toBe("anthropic");
  expect(st.user.find((k) => k.key === "providers.anthropic.apiKey")).toMatchObject({ secret: true, value: null });
  expect(st.csrfRefused).toBe(0);
});

test("conflict: per-key pick, all from Cloud, then one from the machine; and this machine only", async ({ page }) => {
  const st = await mockCloud(page, {
    changes: {
      "m-desk": [
        change({ key: "providers.default", kind: "changed", shown: "openai", cloud: "anthropic" }),
        change({ key: "providers.anthropic.apiKey", kind: "changed", shown: "••••AAAA", secret: true, cloud: "••••x9Qa" }),
        change({ key: "permissions.commit", kind: "changed", shown: "ask", cloud: "allow" }),
      ],
    },
  });
  await page.goto("/machines/m-desk");
  const detail = page.getByRole("complementary", { name: "Machine details" });
  const rows = detail.getByRole("group", { name: "narut-desktop and Orrery Cloud differ" });
  await expect(rows).toBeVisible();
  await expect(rows.locator('[data-key="providers.anthropic.apiKey"] [data-side="cloud"] .lc-v')).toHaveText("••••x9Qa");

  await rows.getByRole("button", { name: "All from Cloud" }).click();
  await rows.getByRole("tablist", { name: "Keep for providers.default" }).getByRole("tab", { name: "Machine" }).click();
  await expect(rows.locator('[data-key="providers.default"] [data-side="machine"]')).toHaveClass(/picked/);
  await expect(rows.locator('[data-key="permissions.commit"] [data-side="cloud"]')).toHaveClass(/picked/);
  await rows.getByRole("button", { name: "Apply 3 keys" }).click();

  expect(st.writes).toContainEqual({
    method: "POST",
    path: "/machines/m-desk/changes/resolve",
    body: { upload: ["providers.default"], use_cloud: ["providers.anthropic.apiKey", "permissions.commit"] },
  });
  // Answered: the section goes.
  await expect(detail.getByRole("group", { name: "narut-desktop and Orrery Cloud differ" })).toHaveCount(0);
  expect(st.user.find((k) => k.key === "providers.default")?.value).toBe("openai");
});

test("conflict: keep on this machine only uploads into its own layer", async ({ page }) => {
  const st = await mockCloud(page, { changes: { "m-desk": [change({ key: "providers.default", kind: "changed", shown: "openai", cloud: "anthropic" })] } });
  await page.goto("/machines/m-desk");
  const rows = page.getByRole("group", { name: "narut-desktop and Orrery Cloud differ" });
  await rows.getByRole("button", { name: "Keep on narut-desktop only" }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/machines/m-desk/changes/resolve", body: { upload: ["providers.default"], use_cloud: [], scope: "machine" } });
  expect(st.machineLayers["m-desk"]!.find((k) => k.key === "providers.default")?.value).toBe("openai");
  await expect(page.locator(".cw-toast", { hasText: "Kept on narut-desktop only" })).toBeVisible();
});

test("a hand edit: said on the agent defaults and providers, answered Sync to Cloud or Use Cloud's on the machine", async ({ page }) => {
  const st = await mockCloud(page, {
    changes: {
      "m-desk": [
        change({ key: "providers.default", kind: "changed", shown: "gemini", cloud: "anthropic", origin: "hand" }),
        change({ key: "providers.openai.apiKey", kind: "added", shown: "••••9z9z", secret: true, origin: "hand" }),
        change({ key: "providers.gemini.model", kind: "changed", shown: "gemini-2.5-flash", cloud: "gemini-2.5-pro", origin: "flow" }),
      ],
    },
  });

  // Agent defaults: the default's change, not the provider key's; a flow's is never asked.
  await page.goto("/extensions?machine=m-desk&tab=agents");
  const banner = page.locator('.lc-banner[data-machine="m-desk"]');
  await expect(banner).toHaveCount(1);
  await expect(banner).toContainText("narut-desktop changed providers.default locally");
  await expect(banner).not.toContainText("providers.gemini.model");
  // Providers: the key it added.
  await page.goto("/extensions?machine=m-desk&tab=providers");
  await expect(page.locator('.lc-banner[data-machine="m-desk"]')).toContainText("providers.openai.apiKey");
  // The user layer's view names every machine's.
  await page.goto("/extensions?machine=__user__&tab=agents");
  await expect(page.locator('.lc-banner[data-machine="m-desk"]')).toBeVisible();
  // Another machine: nothing of narut-desktop's.
  await page.goto("/extensions?machine=m-cloud1&tab=agents");
  await expect(page.locator(".agent-defaults")).toBeVisible();
  await expect(page.locator(".lc-banner")).toHaveCount(0);

  await page.goto("/extensions?machine=m-desk&tab=agents");
  await page.locator('.lc-banner[data-machine="m-desk"]').getByRole("button", { name: "Review" }).click();
  await expect(page).toHaveURL(/\/machines\/m-desk$/);

  const def = page.locator('.lc-hand[data-key="providers.default"]');
  await expect(def).toContainText("narut-desktop changed providers.default locally");
  await expect(def).toContainText("gemini · Cloud: anthropic");
  await expect(def).toContainText("keeps its own value until you answer");
  await def.getByRole("button", { name: "Sync to Cloud" }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/machines/m-desk/changes/resolve", body: { upload: ["providers.default"], use_cloud: [] } });
  await expect(page.locator(".cw-toast", { hasText: "providers.default synced to Orrery Cloud" })).toBeVisible();
  await expect(page.locator('.lc-hand[data-key="providers.default"]')).toHaveCount(0);

  const key = page.locator('.lc-hand[data-key="providers.openai.apiKey"]');
  await expect(key).toContainText("••••9z9z · Cloud: not set");
  await key.getByRole("button", { name: "Use Cloud's" }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/machines/m-desk/changes/resolve", body: { upload: [], use_cloud: ["providers.openai.apiKey"] } });
  await expect(page.locator(".lc-hand")).toHaveCount(0);
  await expect(page.getByRole("complementary", { name: "Machine details" }).getByLabel("Local changes")).toHaveCount(0);
});

test("a server without the route: no section, no error", async ({ page }) => {
  await mockCloud(page, { changes: null });
  await page.goto("/machines/m-desk");
  await expect(page.getByRole("complementary", { name: "Machine details" })).toBeVisible();
  await expect(page.locator(".local-changes")).toHaveCount(0);
  await page.goto("/extensions?machine=m-desk&tab=agents");
  await expect(page.locator(".agent-defaults")).toBeVisible();
  await expect(page.locator(".lc-banner")).toHaveCount(0);
});

test("no provider: New session warns for a machine without one, with the way into Providers", async ({ page }) => {
  const base = defaultState();
  // Cloud holds no provider; cloud-orrery-1's node says it has one of its own.
  const user = base.user.filter((k) => !k.key.startsWith("providers."));
  const machines = base.machines.map((m) => (m["id"] === "m-cloud1" ? { ...m, provider: "ollama" } : m));
  await mockCloud(page, { user, machines });
  await page.goto("/machines");
  await expect(page.locator("article.machine-card")).toHaveCount(3);

  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await dialog.getByRole("radio", { name: /cloud-orrery-1/ }).click();
  await expect(dialog.locator(".ns-noprov")).toHaveCount(0);

  await dialog.getByRole("radio", { name: /narut-desktop/ }).click();
  const warn = dialog.locator(".ns-noprov");
  await expect(warn).toContainText("narut-desktop has no provider yet.");
  await expect(warn).toContainText("type /providers in it, or set one in Cloud");
  await warn.getByRole("button", { name: "Set up a provider" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page).toHaveURL(/\/extensions\?.*machine=m-desk.*tab=providers|\/extensions\?.*tab=providers.*machine=m-desk/);
  await expect(page.locator('[data-provider="openai"]')).toContainText("not configured");
});
