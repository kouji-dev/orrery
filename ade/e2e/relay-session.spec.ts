import { expect, Page, test } from "@playwright/test";

import { blur, boot, frames } from "./fixtures/harness";

/**
 * E2E for relayed sessions (platform plan 05): sign in to Orrery Cloud with a
 * device code, list the account's machines and their sessions, attach to one
 * through the relay, and start a new session on a machine with `sessions.new`.
 *
 * The dev server has no Tauri side, so the cloud and the relay are scripted
 * in the page (`FixtureHarnessBackend`: the cloud's answers, and a WebSocket
 * that speaks the relay's `/client/<machine>/<session>` route — Hello with
 * the client token, HelloAck or the relay's "offline" refusal, frames,
 * replies). The real Rust half (token store, device code, `/machines`,
 * `/sessions`, the ticket) is covered by `cargo test -p orrery-ade --lib cloud`.
 */

const CLOUD = {
  machines: [
    { id: "m-gpu", name: "gpu-box", presence: "online", os: "linux" },
    { id: "m-old", name: "old-box", presence: "offline", os: "windows" },
  ],
  nodes: {
    "m-gpu": { sessions: [{ id: "api-refactor", label: "/w/api", clients: 0, started_ms: 1 }] },
  },
};

const FIXTURE = { sessions: [], script: frames("consent-prompt"), cloud: CLOUD };

async function openChat(page: Page): Promise<void> {
  await blur(page);
  await page.keyboard.press("Control+Shift+P");
  await expect(page.locator(".kj-command-palette__input")).toBeFocused();
  await page.keyboard.type("Harness Chat");
  // the unfiltered list already holds the row: wait for the filter to put it
  // first, then take it (Enter on a stale list ran whatever was first)
  const row = page.locator(".kj-command-palette__list [role=option]").first();
  await expect(row).toContainText("New Harness Chat");
  await row.click();
  await expect(page.locator("app-harness-session-picker")).toBeVisible();
}

test("signs in with a device code, then lists the machines and their sessions", async ({ page }) => {
  await boot(page, FIXTURE);
  await openChat(page);
  const relay = page.getByTestId("hc-relay");
  await expect(relay).toContainText("Sign in to Orrery Cloud");
  await relay.getByTestId("cloud-relay").locator("input").fill("https://relay.fixture");
  await relay.getByTestId("cloud-sign-in-start").click();
  // the code shows while it waits (the browser is opened for the person)…
  await expect(relay.getByTestId("cloud-code")).toContainText("ABCD-EFGH");
  // …and once approved the machines arrive
  await expect(relay.getByTestId("cloud-machine")).toHaveCount(2);
  const gpu = relay.getByTestId("cloud-machine").filter({ hasText: "gpu-box" });
  await expect(gpu).toContainText("online");
  await expect(gpu.getByTestId("cloud-session")).toContainText("api-refactor");
  const old = relay.getByTestId("cloud-machine").filter({ hasText: "old-box" });
  await expect(old).toContainText("orrery node up");
});

test("attaches to a session on another machine through the relay, and answers consent", async ({ page }) => {
  await boot(page, { ...FIXTURE, cloud: { ...CLOUD, signedIn: true } });
  await openChat(page);
  await page.getByTestId("hc-relay").getByTestId("cloud-session").first().click();
  await expect(page.getByTestId("hc-address")).toHaveText("m-gpu/api-refactor");
  await expect(page.locator("app-harness-chat-panel")).toContainText("gpu-box");
  const opened = await page.evaluate(() => (window as unknown as { __ORRERY_HARNESS__: { relayOpened: string[] } }).__ORRERY_HARNESS__.relayOpened);
  expect(opened).toContain("ws://relay.fixture/client/m-gpu/api-refactor");

  const chat = page.locator("orrery-chat");
  await chat.locator("textarea").first().fill("clean the build");
  await chat.locator("textarea").first().press("Enter");
  const consent = page.locator("orrery-consent");
  await expect(consent).toContainText("rm -rf target");
  await consent.getByRole("button", { name: /allow/i }).first().click();
  await expect(consent).toHaveCount(0);
});

test("New session on a machine takes its repository on the wire (sessions.new)", async ({ page }) => {
  await boot(page, { ...FIXTURE, cloud: { ...CLOUD, signedIn: true } });
  await openChat(page);
  await page.getByTestId("hc-relay").getByTestId("cloud-machine").filter({ hasText: "gpu-box" }).getByTestId("cloud-new-session").click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await expect(dialog.getByTestId("hc-where-machine")).toHaveAttribute("aria-checked", "true");
  await dialog.getByTestId("hc-first").locator("textarea").fill("remove the build directory");
  await dialog.getByTestId("hc-first").locator("textarea").press("Control+Enter");
  await expect(page.getByTestId("hc-address")).toHaveText("m-gpu/m-gpu-1");
  // the node ran the prompt itself: the consent of its first turn shows
  await expect(page.locator("orrery-consent")).toContainText("rm -rf target");
  const asked = await page.evaluate(() =>
    (window as unknown as { __ORRERY_HARNESS__: { remote: Map<string, { sent: { t: string }[] }> } }).__ORRERY_HARNESS__.remote.get("m-gpu")!.sent.filter((r) => r.t === "sessions.new"),
  );
  expect(asked).toEqual([expect.objectContaining({ prompt: "remove the build directory" })]);
});

test("a refused token and an unreachable cloud each say what to do", async ({ page }) => {
  await boot(page, { ...FIXTURE, cloud: { ...CLOUD, signedIn: true, unauthorized: true } });
  await openChat(page);
  await expect(page.getByTestId("cloud-unauthorized")).toContainText("sign in again");
  await boot(page, { ...FIXTURE, cloud: { ...CLOUD, signedIn: true, offline: true } });
  await openChat(page);
  await expect(page.getByTestId("cloud-unreachable")).toContainText("check the address");
});

test("Settings → Orrery Cloud shows the sign-in and the machines, and signs out", async ({ page }) => {
  await boot(page, { ...FIXTURE, cloud: { ...CLOUD, signedIn: true } });
  await blur(page);
  await page.keyboard.press("Control+,");
  await page.locator(".set-nav-item", { hasText: "Orrery Cloud" }).click();
  await expect(page.getByTestId("cloud-signed-in")).toContainText("relay.fixture");
  await expect(page.getByTestId("cloud-machine")).toHaveCount(2);
  await page.getByTestId("cloud-sign-out").click();
  await expect(page.getByTestId("cloud-relay")).toBeVisible();
});
