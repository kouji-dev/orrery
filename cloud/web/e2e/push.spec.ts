/**
 * The PWA's push path in Chrome's phone emulation: the service worker
 * registered, a push from cloud/server (`{kind, machine_id, session_id}`,
 * ids only) delivered to it over CDP, the notification it shows, and the
 * page that notification opens: the session with its consent in the bottom
 * sheet. The subscription itself asks `GET /push/vapid` for the key.
 */
import { createECDH } from "node:crypto";

import { expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

// The full Chromium (new headless): the headless shell always reports notifications as denied.
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, channel: "chromium" });

function vapidPublicKey(): string {
  const ecdh = createECDH("prime256v1");
  ecdh.generateKeys();
  return ecdh.getPublicKey().toString("base64url");
}

test("push: subscribe with the server's VAPID key; a needs-you push opens the session's consent sheet", async ({ page, context, browserName }) => {
  test.skip(browserName !== "chromium", "CDP push delivery is Chromium only");
  const key = vapidPublicKey();
  const st = await mockCloud(page, { scenario: "consent-prompt", stopAfter: "orrery.consent.request" });
  await page.route("**/api/v1/push/vapid", (r) => r.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ public_key: key }) }));
  await context.grantPermissions(["notifications"], { origin: new URL(test.info().project.use.baseURL ?? "http://127.0.0.1:4311").origin });

  await page.goto("/settings");
  // The boot screen lasts ~1.2 s from the first render: skip it if it is still up.
  await page.getByRole("button", { name: "Skip" }).click({ timeout: 2_000 }).catch(() => undefined);
  await page.getByRole("button", { name: "Turn on" }).first().click();

  // The browser's push service decides whether a subscription is possible:
  // either it is registered with the server, or the page says why not.
  const outcome = await Promise.race([
    page.waitForRequest((r) => r.url().endsWith("/api/v1/push/subscriptions") && r.method() === "POST", { timeout: 15_000 }).then(() => "subscribed"),
    page.getByText(/Could not turn on notifications/).waitFor({ timeout: 15_000 }).then(() => "refused"),
  ]);
  test.info().annotations.push({ type: "push subscription", description: outcome });
  if (outcome === "subscribed") {
    const sub = st.writes.find((w) => w.path === "/push/subscriptions")?.body as { endpoint: string; keys: { p256dh: string; auth: string } } | undefined;
    expect(sub?.endpoint).toMatch(/^https:\/\//);
    expect(sub?.keys.p256dh).toBeTruthy();
  }

  // The worker is there either way (registered before subscribing); deliver a push to it.
  const reg = await page.evaluate(async () => {
    const r = await navigator.serviceWorker.ready;
    return { scope: r.scope };
  });
  const cdp = await context.newCDPSession(page);
  await cdp.send("ServiceWorker.enable");
  const regs = await new Promise<{ registrationId: string; scopeURL: string }[]>((resolve) => {
    cdp.on("ServiceWorker.workerRegistrationUpdated", (e: { registrations: { registrationId: string; scopeURL: string }[] }) => {
      if (e.registrations.length) resolve(e.registrations);
    });
  });
  const id = regs.find((r) => r.scopeURL === reg.scope)?.registrationId ?? regs[0]!.registrationId;
  await cdp.send("ServiceWorker.deliverPushMessage", {
    origin: new URL(reg.scope).origin,
    registrationId: id,
    data: JSON.stringify({ kind: "needs", machine_id: "m-cloud1", session_id: "api-refactor" }),
  });

  // The worker shows a notification that opens the session with ?review=1.
  await expect
    .poll(async () => page.evaluate(async () => (await (await navigator.serviceWorker.ready).getNotifications()).map((n) => ({ body: n.body, url: (n.data as { url?: string })?.url }))), { timeout: 10_000 })
    .toContainEqual({ body: "api-refactor needs you", url: "/sessions/m-cloud1/api-refactor?review=1" });

  // What a tap does (notificationclick navigates there): the consent sheet.
  await page.goto("/sessions/m-cloud1/api-refactor?review=1");
  const sheet = page.locator("cw-consent-sheet");
  await expect(sheet).toBeVisible({ timeout: 10_000 });
  await expect(sheet).toContainText("Run a command?");
});

test("desktop: a session opened from a push (?review=1) puts the waiting consent in the sheet", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 908 });
  await mockCloud(page, { scenario: "consent-prompt", stopAfter: "orrery.consent.request" });
  await page.goto("/sessions/m-cloud1/api-refactor?review=1");
  await expect(page.locator("cw-consent-sheet")).toBeVisible({ timeout: 10_000 });
});

/** Playwright's Chromium has no push service: a stand-in PushManager, its subscription kept in localStorage. */
function fakePush(): void {
  const KEY = "fake-push-sub";
  const bytes = (k: string) => Uint8Array.from(atob(k.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(k.length / 4) * 4, "=")), (c) => c.charCodeAt(0));
  const b64 = (b: ArrayBuffer) => btoa(String.fromCharCode(...new Uint8Array(b))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  const made = (k: string) => ({
    options: { applicationServerKey: bytes(k).buffer },
    toJSON: () => ({ endpoint: `https://push.example/${k.slice(-8)}`, keys: { p256dh: "p", auth: "a" } }),
    unsubscribe: async () => {
      localStorage.removeItem(KEY);
      return true;
    },
  });
  PushManager.prototype.getSubscription = async () => {
    const k = localStorage.getItem(KEY);
    return (k ? made(k) : null) as unknown as PushSubscription;
  };
  PushManager.prototype.subscribe = async (o?: PushSubscriptionOptionsInit) => {
    const k = b64(o!.applicationServerKey as ArrayBuffer);
    localStorage.setItem(KEY, k);
    return made(k) as unknown as PushSubscription;
  };
}

test("push: sent to the server again at each start, made again for a new VAPID key, and gone with the sign-out", async ({ page, context }) => {
  const st = await mockCloud(page);
  let key = vapidPublicKey();
  let ids = 0;
  const posted: string[] = [];
  const deleted: string[] = [];
  await page.route("**/api/v1/push/vapid", (r) => r.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ public_key: key }) }));
  await page.route("**/api/v1/push/subscriptions**", async (r) => {
    const req = r.request();
    if (req.method() === "DELETE") {
      // Before the sign-out, or the server could not know whose it is.
      deleted.push(`${req.url().split("/").pop()} signedIn=${st.signedIn}`);
      return r.fulfill({ status: 204, body: "" });
    }
    posted.push((req.postDataJSON() as { endpoint: string }).endpoint);
    ids += 1;
    return r.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ id: `sub-${ids}` }) });
  });
  await page.addInitScript(fakePush);
  await context.grantPermissions(["notifications"], { origin: new URL(test.info().project.use.baseURL ?? "http://127.0.0.1:4311").origin });
  const skipBoot = () => page.getByRole("button", { name: "Skip" }).click({ timeout: 2_000 }).catch(() => undefined);

  await page.goto("/settings");
  await skipBoot();
  await page.getByRole("button", { name: "Turn on" }).first().click();
  await expect(page.getByText(/^On · pushes when/)).toBeVisible();
  expect(posted).toHaveLength(1);

  // The next start sends the same one again: a row the server lost is back.
  await page.reload();
  await expect.poll(() => posted.length).toBe(2);
  expect(posted[1]).toBe(posted[0]);

  // The server's key changed: the old subscription can no longer be delivered to.
  key = vapidPublicKey();
  await page.reload();
  await expect.poll(() => posted.length).toBe(3);
  expect(posted[2]).toBe(`https://push.example/${key.slice(-8)}`);

  await skipBoot();
  await page.getByRole("button", { name: "Sign out of this device" }).click();
  await expect(page).toHaveURL(/\/sign-in/);
  expect(deleted).toEqual(["sub-3 signedIn=true"]);
  expect(await page.evaluate(() => [localStorage.getItem("fake-push-sub"), localStorage.getItem("orrery.cloud.push-subscription")])).toEqual([null, null]);
});
