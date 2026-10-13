/**
 * The PWA offline (platform plan 06; decisions log 103), on the BUILT app:
 * the service worker caches only in a production build, so this spec builds
 * `dist/` once and serves it from its own static server (SPA fallback), with
 * the API mocked by route interception as everywhere else.
 *
 * Online once, then an offline reload: the shell, the last session list, and
 * a notice naming what works and what does not; never a blank page or the
 * browser's error. Back online: live again without a reload.
 *
 * `OFFLINE_E2E_NO_BUILD=1` reuses an existing `dist/` (faster reruns).
 */
import { execSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { type BrowserContext, type Page, expect, test } from "@playwright/test";

import { mockCloud } from "./mock-api";

const WEB = resolve(fileURLToPath(import.meta.url), "..", "..");
const DIST = join(WEB, "dist", "cloud-web", "browser");
const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".webmanifest": "application/manifest+json",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".json": "application/json",
  ".woff2": "font/woff2",
};

let server: Server | undefined;
let base = "";

test.describe.configure({ mode: "serial" });
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, serviceWorkers: "allow" });

test.beforeAll(async () => {
  test.setTimeout(400_000);
  if (process.env["OFFLINE_E2E_NO_BUILD"] !== "1" || !existsSync(join(DIST, "index.html"))) {
    execSync("pnpm exec ng build", { cwd: WEB, stdio: "ignore" });
  }
  server = createServer((req, res) => {
    const path = decodeURIComponent(new URL(req.url ?? "/", "http://x").pathname);
    let file = normalize(join(DIST, path));
    if (!file.startsWith(DIST) || !existsSync(file) || statSync(file).isDirectory()) file = join(DIST, "index.html");
    res.writeHead(200, { "Content-Type": TYPES[extname(file)] ?? "application/octet-stream", "Cache-Control": "no-cache" });
    res.end(readFileSync(file));
  });
  await new Promise<void>((r) => server!.listen(0, "127.0.0.1", r));
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
});

test.afterAll(async () => {
  await new Promise<void>((r) => (server ? server.close(() => r()) : r()));
});

/** Online first load: the worker controls the page and has cached index.html and every bundle the page loaded. */
async function loadOnline(page: Page): Promise<void> {
  await page.goto(`${base}/sessions`);
  await page.getByRole("button", { name: "Skip" }).click();
  await expect(page.getByRole("heading", { name: "Sessions" })).toBeVisible({ timeout: 10_000 });
  await expect(page.locator(".s-row")).toHaveCount(3);
  await page.waitForFunction(() => !!navigator.serviceWorker.controller, null, { timeout: 15_000 });
  const bundles = await page.evaluate(() =>
    performance
      .getEntriesByType("resource")
      .map((e) => e.name)
      .filter((n) => /\/(main|chunk|styles)-\w+\.(js|css)$/.test(n)),
  );
  expect(bundles.length).toBeGreaterThan(1);
  await expect
    .poll(
      () =>
        page.evaluate(async (want) => {
          const name = (await caches.keys()).find((k) => k.startsWith("orrery-cloud"));
          if (!name) return false;
          const c = await caches.open(name);
          const have = await Promise.all(["/index.html", ...want].map((u) => c.match(u)));
          return have.every(Boolean);
        }, bundles),
      { timeout: 15_000 },
    )
    .toBe(true);
}

/** Drops only the abort above; mockCloud's routes answer again. */
async function goOnline(page: Page, context: BrowserContext, abort: Parameters<Page["unroute"]>[1]): Promise<void> {
  await page.unroute("**/api/v1/**", abort);
  await context.setOffline(false);
}

/** Offline the way a phone is: the browser's network gone and nothing answering /api/. Returns the way back. */
async function offline(page: Page, context: BrowserContext): Promise<() => Promise<void>> {
  const abort = (r: Parameters<Parameters<Page["route"]>[1]>[0]) => r.abort("internetdisconnected");
  await page.route("**/api/v1/**", abort);
  await context.setOffline(true);
  return () => goOnline(page, context, abort);
}

test("offline: reload shows the shell, the last list and what needs a connection; back online it reconnects without a reload", async ({ page, context }) => {
  const st = await mockCloud(page, { scenario: "consent-prompt", stopAfter: "orrery.consent.request" });
  await loadOnline(page);

  const online = await offline(page, context);
  await page.reload();
  await page.getByRole("button", { name: "Skip" }).click();

  // The shell, not a blank page or chrome-error://.
  expect(page.url()).toBe(`${base}/sessions`);
  await expect(page.getByRole("heading", { name: "Sessions" })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();

  // The notice: what works (the last list, with its time) and what does not.
  const note = page.locator(".offline-note");
  await expect(note).toBeVisible();
  await expect(note).toHaveAttribute("role", "status");
  await expect(note).toContainText("You're offline");
  await expect(note).toContainText(/Showing your sessions as of \d{1,2}:\d{2}/);
  await expect(note).toContainText("Sending messages and answering consent prompts need a connection");

  // The list from the last load.
  await expect(page.locator(".needs-card")).toContainText("api-refactor");
  await expect(page.locator(".s-row")).toHaveCount(3);
  await expect(page.getByText("docs-platform")).toBeVisible();
  await expect(page.getByText("Could not load your sessions")).toHaveCount(0);

  // Phone widths, both themes: no sideways scroll, the notice stays inside.
  for (const theme of ["graphite", "paper"] as const) {
    await page.evaluate((t) => {
      localStorage.setItem("orrery.cloud.theme", t);
      document.documentElement.setAttribute("data-theme", t === "paper" ? "orrery-light" : "orrery");
    }, theme);
    for (const width of [360, 430]) {
      await page.setViewportSize({ width, height: 800 });
      await expect(note).toBeVisible();
      const box = await note.boundingBox();
      expect(box!.x).toBeGreaterThanOrEqual(0);
      expect(box!.x + box!.width).toBeLessThanOrEqual(width);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      await test.info().attach(`offline-${theme}-${width}`, { body: await page.screenshot(), contentType: "image/png" });
    }
    const colours = await note.evaluate((el) => ({ bg: getComputedStyle(el).backgroundColor, fg: getComputedStyle(el).color }));
    expect(colours.bg).not.toBe(colours.fg);
  }
  await page.evaluate(() => localStorage.setItem("orrery.cloud.theme", "graphite"));

  // A session that started while the phone was offline shows once it is back, with no reload.
  st.sessions.push({ machine_id: "m-desk", id: "fresh-one", title: "Started while you were offline", repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: Math.floor(Date.now() / 1000) });
  let navigations = 0;
  page.on("framenavigated", (f) => {
    if (f === page.mainFrame()) navigations += 1;
  });
  await online();
  await expect(note).toBeHidden({ timeout: 12_000 });
  await expect(page.getByText("fresh-one")).toBeVisible();
  expect(navigations).toBe(0);
});

test("offline with nothing kept yet: the shell says so instead of a blank page", async ({ page, context }) => {
  await mockCloud(page);
  await loadOnline(page);
  await page.evaluate(() => localStorage.removeItem("orrery.cloud.snapshot.v1"));
  const online = await offline(page, context);
  await page.reload();
  await page.getByRole("button", { name: "Skip" }).click();
  const note = page.locator(".offline-note");
  await expect(note).toContainText("You're offline");
  await expect(note).toContainText("Your sessions show once Orrery Cloud answers");
  await expect(page.locator(".load-error")).toContainText("Could not load your sessions");
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
  await online();
  await expect(note).toBeHidden({ timeout: 12_000 });
  await expect(page.locator(".s-row")).toHaveCount(3);
});

test("install: Chromium finds the manifest installable; 192/512 and maskable icons; theme colours for both themes", async ({ page, context }) => {
  await mockCloud(page);
  await loadOnline(page);

  const m = (await (await page.request.get(`${base}/manifest.webmanifest`)).json()) as {
    name: string;
    short_name: string;
    start_url: string;
    display: string;
    theme_color: string;
    background_color: string;
    icons: { src: string; sizes: string; type: string; purpose?: string }[];
  };
  expect(m.name).toBe("Orrery Cloud");
  expect(m.short_name).toBe("Orrery");
  expect(m.display).toBe("standalone");
  expect(m.start_url).toBe("/sessions");
  expect(m.theme_color).toMatch(/^#[0-9a-f]{6}$/i);
  expect(m.background_color).toMatch(/^#[0-9a-f]{6}$/i);
  for (const [size, purpose] of [
    ["192x192", undefined],
    ["512x512", undefined],
    ["512x512", "maskable"],
  ] as const) {
    const icon = m.icons.find((i) => i.sizes === size && i.purpose === purpose);
    expect(icon, `${size} ${purpose ?? "any"}`).toBeTruthy();
    const png = await (await page.request.get(`${base}${icon!.src}`)).body();
    // IHDR: width and height at bytes 16..24.
    expect(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`).toBe(size);
  }

  // Chromium's own installability check (what decides `beforeinstallprompt`).
  const cdp = await context.newCDPSession(page);
  const manifest = (await cdp.send("Page.getAppManifest")) as { errors: { message: string }[]; url: string };
  expect(manifest.url).toBe(`${base}/manifest.webmanifest`);
  expect(manifest.errors).toEqual([]);
  const install = (await cdp.send("Page.getInstallabilityErrors")) as { installabilityErrors: { errorId: string }[] };
  expect(install.installabilityErrors.map((e) => e.errorId)).toEqual([]);

  // The browser chrome follows the theme: graphite's panel, then paper's.
  const meta = () => page.locator('meta[name="theme-color"]').getAttribute("content");
  expect(await meta()).toBe("#17181a");
  await page.evaluate(() => localStorage.setItem("orrery.cloud.theme", "paper"));
  await page.reload();
  await page.getByRole("button", { name: "Skip" }).click();
  await expect.poll(meta).toBe("#e8e8e8");
});
