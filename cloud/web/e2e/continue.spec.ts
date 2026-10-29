import { type Route, expect, test } from "@playwright/test";

import { defaultState, mockCloud } from "./mock-api";

/**
 * Plan 14 step 7 / decision 0023 §4: a session whose machine is off is read from Cloud, and
 * "Start & continue" brings it back: attach, power the instance on and wait, or show the command
 * for an own computer. "Move to…" lists every online machine, computers too.
 */

const now = () => Math.floor(Date.now() / 1000);

function offlineSession(machine: "m-build" | "m-cloud1") {
  const base = defaultState();
  const machines = base.machines.map((m) => (m["id"] === machine ? { ...m, presence: "offline", last_seen_at: now() - 7200 } : m));
  const name = machine === "m-build" ? "build-box" : "cloud-orrery-1";
  return {
    machines,
    sessions: [...base.sessions.filter((s) => s["machine_id"] !== machine), { machine_id: machine, id: "nightly", title: "Fix the nightly build", repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: now() - 7200 }],
    kept: [{ id: "nightly", machine_id: machine, machine_name: name, presence: "offline", epoch: 1, lease: "expired", title: "Fix the nightly build", entries: 1, last: { epoch: 1, seq: 1 }, updated_at: now() - 7200, offline_since: now() - 7200, unsynced: 0, forks: [] }],
    keptLog: { nightly: [{ epoch: 1, seq: 1, kind: "branch", key: "branch:b1", hash: "h", at: now() - 7300, body: { id: "b1" } }] },
  };
}

test("an own computer is off: Start & continue shows the command to run on it", async ({ page }) => {
  const st = await mockCloud(page, { ...offlineSession("m-build"), continueAs: { nightly: { action: "start_node", machine_id: "m-build", command: "orrery node up" } } });
  await page.goto("/sessions/m-build/nightly");
  const bar = page.getByTestId("continue-bar");
  await bar.getByRole("button", { name: "Start & continue" }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/sessions/nightly/continue", body: null });
  await expect(bar).toContainText("Start Orrery on build-box");
  await expect(bar.locator("code")).toHaveText("orrery node up");
});

test("Move to… on an offline session lists every online machine, computers and instances", async ({ page }) => {
  await mockCloud(page, offlineSession("m-build"));
  await page.goto("/sessions/m-build/nightly");
  const bar = page.getByTestId("continue-bar");
  await expect(bar.getByRole("button", { name: "narut-desktop" })).toBeVisible();
  await expect(bar.getByRole("button", { name: "cloud-orrery-1" })).toBeVisible();
  // Not itself, and not an offline one.
  await expect(bar.getByRole("button", { name: "build-box" })).toHaveCount(0);
});

test("an instance is off: Start & continue powers it on, waits for it, then attaches", async ({ page }) => {
  const setup = offlineSession("m-cloud1");
  const st = await mockCloud(page, setup);
  let calls = 0;
  await page.route("**/api/v1/sessions/nightly/continue", async (route: Route) => {
    calls += 1;
    const body = calls === 1 ? { action: "powering_on", machine_id: "m-cloud1", instance_id: "i-1" } : { action: "attach", machine_id: "m-cloud1" };
    // The instance is up by the time the page asks again.
    if (calls === 1) setTimeout(() => { const m = st.machines.find((x) => x["id"] === "m-cloud1"); if (m) m["presence"] = "online"; }, 1000);
    await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
  });
  await page.goto("/sessions/m-cloud1/nightly");
  const bar = page.getByTestId("continue-bar");
  await bar.getByRole("button", { name: "Start & continue" }).click();
  await expect(bar).toContainText("Powering on cloud-orrery-1");
  // Online: the bar goes and the live chat attaches.
  await expect(bar).toHaveCount(0, { timeout: 15_000 });
  await expect.poll(() => calls, { timeout: 10_000 }).toBe(2);
});
