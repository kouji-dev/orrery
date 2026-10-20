import { expect, test } from "@playwright/test";

import { defaultState, mockCloud } from "./mock-api";

/**
 * A session whose machine is offline is read from Orrery Cloud (platform decision 0013 §7,
 * plan 12 step 2): read-only, "Node offline since … · n not synced", and "Move to cloud".
 */
test("an offline machine's session reads from Cloud, read-only, saying what is not synced", async ({ page }) => {
  const now = Math.floor(Date.now() / 1000);
  const base = defaultState();
  const turn = (seq: number, payload: unknown) => ({ epoch: 1, seq, kind: "turn", key: `turn:t${seq}`, hash: "h", at: now - 7300 + seq, body: { id: `t${seq}`, payload } });
  const st = await mockCloud(page, {
    sessions: [...base.sessions, { machine_id: "m-build", id: "nightly", title: "Fix the nightly build", repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: now - 7200, unsynced: 4 }],
    kept: [{ id: "nightly", machine_id: "m-build", machine_name: "build-box", presence: "offline", epoch: 1, lease: "expired", title: "Fix the nightly build", entries: 3, last: { epoch: 1, seq: 3 }, updated_at: now - 7200, offline_since: now - 7200, unsynced: 4, forks: [] }],
    keptLog: {
      nightly: [
        { epoch: 1, seq: 1, kind: "branch", key: "branch:b1", hash: "h", at: now - 7300, body: { id: "b1" } },
        turn(2, { t: "user", input: { text: "Why does the nightly build fail?" } }),
        turn(3, { t: "assistant", content: [{ t: "text", text: "The cache key changed; **pnpm-lock.yaml** moved." }], usage: {} }),
      ],
    },
  });
  await page.goto("/sessions/m-build/nightly");

  const kept = page.getByRole("region", { name: "Session kept in Orrery Cloud" });
  await expect(kept).toBeVisible();
  await expect(kept.getByRole("status")).toContainText(/Node offline since/);
  await expect(kept.getByRole("status")).toContainText("4 not synced");
  await expect(kept.getByRole("log", { name: "Transcript" })).toContainText("Why does the nightly build fail?");
  await expect(kept.getByRole("log", { name: "Transcript" })).toContainText("The cache key changed");
  // Read-only: no composer, no relay attach.
  await expect(page.locator("orrery-chat")).toHaveCount(0);
  expect(st.hellos).toHaveLength(0);
  await expect(kept.locator("textarea")).toHaveCount(0);

  // "Move to cloud" asks Cloud to move it to the account's cloud machine (decision 0014 §6:
  // the offline source's lease has expired).
  const asked: unknown[] = [];
  await page.route("**/api/v1/sessions/nightly/handoff", async (route) => {
    const req = route.request();
    if (req.method() === "POST") asked.push(JSON.parse(req.postData() ?? "{}"));
    await route.fulfill({
      status: req.method() === "POST" ? 201 : 200,
      contentType: "application/json",
      body: JSON.stringify({
        id: "h-1", session_id: "nightly", source: { machine_id: "m-build", name: "build-box" },
        target: { machine_id: "m-cloud1", name: "cloud-orrery-1" }, state: "done", step: "attached on cloud-orrery-1",
        requested_by: "web", untracked: null, via: "snapshot", code: null, error: null, detail: null,
      }),
    });
  });
  await kept.getByRole("button", { name: "Move this session to the cloud" }).click();
  await expect(page.locator(".cw-toast", { hasText: "Moved to cloud-orrery-1" })).toBeVisible();
  expect(asked).toEqual([{ to: "m-cloud1", client: "web" }]);
});
