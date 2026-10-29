import { type Route, expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

/**
 * "Move to…" on a live session (platform decision 0014 §9, plan 12 step 3):
 * the header's picker asks Cloud (`POST /sessions/:id/handoff`), the
 * untracked files' question is answered on the page, each step shows in the
 * status line, and once the other machine holds the session the page follows
 * it there. The handoff routes are played here; the rest is `mock-api.ts`.
 */
test("Move to… asks Cloud, answers the untracked files, follows the steps and the session", async ({ page }) => {
  await mockCloud(page);
  const asked: Record<string, unknown>[] = [];
  const job = (state: string, step: string | null, extra: Record<string, unknown> = {}) => ({
    id: "h-1",
    session_id: "docs-platform",
    source: { machine_id: "m-desk", name: "narut-desktop" },
    target: { machine_id: "m-cloud1", name: "cloud-orrery-1" },
    state,
    step,
    requested_by: "web",
    untracked: null,
    via: null,
    code: null,
    error: null,
    detail: null,
    ...extra,
  });
  // What Cloud answers as the move goes: the polls walk the job to `done`.
  const steps = [job("ready", "uploading 1.2 KB"), job("claimed", "cloud-orrery-1 is claiming it"), job("done", "attached on cloud-orrery-1")];
  await page.route("**/api/v1/sessions/docs-platform/handoff", async (route: Route) => {
    const req = route.request();
    const json = (data: unknown) => route.fulfill({ status: req.method() === "POST" ? 201 : 200, contentType: "application/json", body: JSON.stringify(data) });
    if (req.method() === "POST") {
      const body = JSON.parse(req.postData() ?? "{}") as Record<string, unknown>;
      asked.push(body);
      // `[handoff] untracked = "ask"`: the source names its untracked files first.
      if (!body["untracked"]) return json(job("failed", null, { code: "untracked_ask", error: "1 untracked file here: move them too, or leave them", detail: { files: ["notes.md"] } }));
      return json(job("asked", "asking narut-desktop"));
    }
    return json(steps.length > 1 ? steps.shift() : steps[0]);
  });

  await page.goto("/sessions/m-desk/docs-platform");
  const chat = page.locator("orrery-chat");
  await expect(chat).toBeVisible();
  await chat.locator('kj-select[aria-label="Move this session to another machine"]').getByRole("button").click();
  // Every online machine of the account but the one it runs on (build-box is off).
  await expect(page.getByRole("option")).toHaveCount(1);
  await page.getByRole("option", { name: /cloud-orrery-1/ }).click();

  const ask = page.getByRole("alert").filter({ hasText: "untracked file" });
  await expect(ask).toContainText("1 untracked file on narut-desktop: notes.md");
  expect(asked[0]).toEqual({ to: "m-cloud1", client: "web" });
  await ask.getByRole("button", { name: "Move them too" }).click();
  expect(asked[1]).toEqual({ to: "m-cloud1", client: "web", untracked: "include" });

  await expect(page.locator(".session-status")).toContainText("Moving to cloud-orrery-1");
  await expect(page.locator(".cw-toast", { hasText: "Moved to cloud-orrery-1" })).toBeVisible({ timeout: 15_000 });
  await expect(page).toHaveURL(/\/sessions\/m-cloud1\/docs-platform$/);
});

test("a move Cloud refuses says why, naming the files, and the session stays", async ({ page }) => {
  await mockCloud(page);
  await page.route("**/api/v1/sessions/docs-platform/handoff", (route: Route) =>
    route.fulfill({
      status: 201,
      contentType: "application/json",
      body: JSON.stringify({
        id: "h-2", session_id: "docs-platform", state: "failed", step: null, requested_by: "web", untracked: null, via: null,
        source: { machine_id: "m-desk", name: "narut-desktop" }, target: { machine_id: "m-cloud1", name: "cloud-orrery-1" },
        code: "secret_file", error: ".env.local: looks like a secret, and a handoff never moves one", detail: { files: [".env.local"] },
      }),
    }),
  );
  await page.goto("/sessions/m-desk/docs-platform");
  await page.locator('orrery-chat kj-select[aria-label="Move this session to another machine"]').getByRole("button").click();
  await page.getByRole("option", { name: /cloud-orrery-1/ }).click();
  await expect(page.locator(".cw-toast", { hasText: "Not moved: .env.local: looks like a secret" })).toBeVisible();
  await expect(page).toHaveURL(/\/sessions\/m-desk\/docs-platform$/);
});
