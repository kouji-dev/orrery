import { expect, test } from "@playwright/test";

import { defaultState, mockCloud } from "./mock-api";

/** Plan 14 / decision 0026: machines grouped by host, power controls that name what they stop, Add a machine and Remove. */

const NOW = () => Math.floor(Date.now() / 1000);

function fixture() {
  const base = defaultState();
  const by = (id: string) => base.machines.find((m) => m["id"] === id)!;
  const dev = { ...by("m-desk"), id: "m-desk-dev", name: "narut-desktop (dev)", active_sessions: 0 };
  const work = { ...by("m-cloud1"), id: "m-cloud1-work", name: "work", created_at: NOW() };
  const hosts = [
    { id: "h-desk", kind: "computer", name: "narut-desktop", machines: [by("m-desk"), dev] },
    { id: "h-cloud", kind: "instance", name: "cloud-orrery-1", instance_id: "i-1", power: "on", machines: [by("m-cloud1"), work] },
    { id: "h-build", kind: "computer", name: "build-box", machines: [by("m-build")] },
  ];
  return { base, hosts, dev, work, machines: [...base.machines, dev, work] };
}

test("grouped by host: two homes on one computer are one group; an instance names its machines", async ({ page }) => {
  const f = fixture();
  await mockCloud(page, { machines: f.machines, hosts: f.hosts });
  await page.goto("/machines");
  const desk = page.getByRole("region", { name: "Host narut-desktop" });
  await expect(desk.locator("article.machine-card")).toHaveCount(2);
  await expect(desk).toContainText("2 machines");
  await expect(desk).toContainText("narut-desktop (dev)");
  const cloud = page.getByRole("region", { name: "Host cloud-orrery-1" });
  await expect(cloud.getByRole("button", { name: /Power off · stops cloud-orrery-1, work/ })).toBeVisible();
  await expect(page.getByRole("region", { name: "Host build-box" }).locator("article.machine-card")).toHaveCount(1);
});

test("power off says which machines it stops, and the answer's names win", async ({ page }) => {
  const f = fixture();
  const st = await mockCloud(page, { machines: f.machines, hosts: f.hosts });
  await page.route("**/api/v1/instances/i-1/power-off", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ machines: ["cloud-orrery-1", "work"] }) }));
  await page.goto("/machines");
  await page.getByRole("region", { name: "Host cloud-orrery-1" }).getByRole("button", { name: /Power off/ }).click();
  await expect(page.locator(".cw-toast", { hasText: "cloud-orrery-1, work stop" })).toBeVisible();
  expect(st.csrfRefused).toBe(0);
});

test("Add a machine on an instance asks Cloud for a named machine", async ({ page }) => {
  const f = fixture();
  const st = await mockCloud(page, { hosts: f.hosts.filter((h) => h.id !== "h-desk") });
  await page.goto("/machines");
  const cloud = page.getByRole("region", { name: "Host cloud-orrery-1" });
  await cloud.getByRole("button", { name: "Add a machine" }).click();
  await cloud.getByLabel("Machine name").fill("work");
  await cloud.getByRole("button", { name: "Add", exact: true }).click();
  expect(st.writes).toContainEqual({ method: "POST", path: "/instances/i-1/machines", body: { name: "work" } });
  await expect(page.locator(".cw-toast", { hasText: "Adding work to cloud-orrery-1" })).toBeVisible();
});

test("Remove: the confirmation names the sessions that go with the machine", async ({ page }) => {
  const f = fixture();
  const sessions = [...f.base.sessions, { machine_id: "m-cloud1-work", id: "scratch", title: null, repo: "kouji-dev/orrery", agent: "main", state: "done", needs_you: false, updated_at: NOW() }];
  const st = await mockCloud(page, { machines: f.machines, hosts: f.hosts, sessions });
  await page.goto("/machines/m-cloud1-work");
  const detail = page.getByRole("complementary", { name: "Machine details" });
  await detail.getByRole("button", { name: "Remove work" }).click();
  await expect(page.getByText("Its sessions (scratch) are removed with it.")).toBeVisible();
  await page.getByRole("alertdialog").getByText("Remove", { exact: true }).click();
  expect(st.writes).toContainEqual({ method: "DELETE", path: "/machines/m-cloud1-work", body: null });
  // The first machine of an instance (default) has no Remove.
  await page.goto("/machines/m-cloud1");
  await expect(detail.getByRole("button", { name: /^Remove / })).toHaveCount(0);
});

test("optional limit: a cap on one machine is a PUT; unset by default", async ({ page }) => {
  const f = fixture();
  const st = await mockCloud(page, { machines: f.machines, hosts: f.hosts });
  await page.goto("/machines/m-cloud1-work");
  const detail = page.getByRole("complementary", { name: "Machine details" });
  await expect(detail.getByRole("button", { name: "Set limit" })).toBeDisabled();
  await detail.getByLabel("CPU cores").fill("2");
  await detail.getByLabel("Memory in MB").fill("2048");
  await detail.getByRole("button", { name: "Set limit" }).click();
  expect(st.writes).toContainEqual({ method: "PUT", path: "/machines/m-cloud1-work/limits", body: { cpu: 2, memory_mb: 2048 } });
});

test("a server without /hosts: every machine still shows, one group each", async ({ page }) => {
  await mockCloud(page);
  await page.goto("/machines");
  await expect(page.locator("article.machine-card")).toHaveCount(3);
  await expect(page.locator(".host-group")).toHaveCount(3);
});
