import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

/**
 * Plan 14 step 5 / decision 0024: the web store follows `GET /events`. A session started
 * elsewhere (the desktop app, a phone) shows within 2 s, without the 10 s poll; `reset` refreshes it all.
 */

const now = () => Math.floor(Date.now() / 1000);
const started = (id: string) => ({ machine_id: "m-desk", id, title: "Started in the desktop app", repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: now() });

test("a session started elsewhere shows within 2 s", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/machines");
  await expect(page.locator(".tc-item")).toHaveCount(3);

  st.sessions.unshift(started("from-the-ade"));
  st.events.push({ id: 1, kind: "session", data: { session_id: "from-the-ade", machine_id: "m-desk", change: "started", version: 1 } });
  await expect(page.locator(".tc-item", { hasText: "from-the-ade" })).toBeVisible({ timeout: 2_000 });
});

test("reset: a full refresh, and a machine event moves presence", async ({ page }) => {
  const st = await mockCloud(page);
  await page.goto("/machines");
  await expect(page.locator("article.machine-card")).toHaveCount(3);

  st.sessions.unshift(started("after-reset"));
  const build = st.machines.find((m) => m["id"] === "m-build")!;
  build["presence"] = "online";
  st.events.push({ id: 1, kind: "reset", data: {} });
  await expect(page.locator(".tc-item", { hasText: "after-reset" })).toBeVisible({ timeout: 2_000 });
  await expect(page.locator("article.machine-card", { hasText: "build-box" }).locator(".mc-state")).not.toHaveText(/offline/i);
});

test("an event already seen is not replayed (Last-Event-ID)", async ({ page }) => {
  const st = await mockCloud(page);
  const ids: string[] = [];
  page.on("request", (r) => {
    if (r.url().includes("/api/v1/events")) ids.push(r.headers()["last-event-id"] ?? "");
  });
  st.events.push({ id: 7, kind: "machine", data: { machine_id: "m-desk", host_id: "h" } });
  await page.goto("/machines");
  await expect.poll(() => ids.at(-1), { timeout: 5_000 }).toBe("7");
});
