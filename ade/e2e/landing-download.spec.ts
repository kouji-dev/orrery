import { test, expect, type Page } from "@playwright/test";
import { createServer, type Server } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join } from "node:path";

/**
 * Landing install and release version (landing/index.html, home.js, version.js).
 *
 * The landing is a static folder outside the Angular app, so this spec serves
 * it with its own tiny http server instead of the config's webServer, and mocks
 * the GitHub releases API at the network layer:
 *   - the home page installs by script (install.sh / install.ps1) in two tabs,
 *     each with a copy button; there is no download dropdown any more;
 *   - API success → every .js-ver shows the release tag;
 *   - API failure → the baked "latest" stays.
 * ade.html keeps a plain "Download free" link to the releases page.
 */

const LANDING = join(process.cwd(), "..", "landing");
const API = "https://api.github.com/repos/kouji-dev/orrery-releases/releases/latest";
const DL = "https://github.com/kouji-dev/orrery-releases/releases/download/v9.9.9";
const EXE = `${DL}/Orrery_9.9.9_x64-setup.exe`;
const RELEASE = {
  tag_name: "v9.9.9",
  assets: [
    { name: "Orrery_9.9.9_x64-setup.exe", browser_download_url: EXE },
    { name: "latest.json", browser_download_url: `${DL}/latest.json` },
  ],
};

const MIME: Record<string, string> = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
};

let server: Server;
let base: string;

test.beforeAll(async () => {
  server = createServer(async (req, res) => {
    const path = (req.url ?? "/").split("?")[0];
    const file = path === "/" ? "/index.html" : path;
    try {
      const body = await readFile(join(LANDING, file));
      res.writeHead(200, { "content-type": MIME[extname(file)] ?? "application/octet-stream" });
      res.end(body);
    } catch {
      res.writeHead(404).end("not found");
    }
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const addr = server.address();
  base = `http://127.0.0.1:${typeof addr === "object" && addr ? addr.port : 0}/`;
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

/** Fresh page: cleared cache, third-party requests stubbed. */
async function open(page: Page, opts: { apiStatus?: number; path?: string } = {}) {
  await page.addInitScript(() => localStorage.clear());
  // Keep the test hermetic: no gtag/fonts traffic off-box.
  await page.route(/googletagmanager\.com|fonts\.(googleapis|gstatic)\.com/, (r) => r.fulfill({ status: 204, body: "" }));
  await page.route(API, (r) =>
    opts.apiStatus
      ? r.fulfill({ status: opts.apiStatus, contentType: "application/json", body: "{}" })
      : r.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(RELEASE) }),
  );
  await page.route(/\/releases\?per_page/, (r) => r.fulfill({ status: 200, contentType: "application/json", body: "[]" }));
  await page.goto(base + (opts.path ?? ""));
}

test("install tabs: macOS · Linux shows install.sh, Windows shows install.ps1", async ({ page }) => {
  await open(page);

  const install = page.locator("#install");
  const unix = install.locator('[data-os-panel="unix"]');
  const win = install.locator('[data-os-panel="win"]');
  await expect(install.getByRole("tab", { name: "macOS · Linux" })).toHaveAttribute("aria-selected", "true");
  await expect(unix.locator("code")).toHaveText("curl -fsSL https://orrery.kouji.dev/install.sh | sh");
  await expect(win).toBeHidden();

  await install.getByRole("tab", { name: "Windows" }).click();
  await expect(install.getByRole("tab", { name: "Windows" })).toHaveAttribute("aria-selected", "true");
  await expect(unix).toBeHidden();
  await expect(win.locator("code")).toHaveText("irm https://orrery.kouji.dev/install.ps1 | iex");
  await expect(win.locator('a[href="https://orrery.kouji.dev/install.ps1"]')).toBeVisible();
});

test("copy button copies the command and says Copied", async ({ page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: base.replace(/\/$/, "") });
  await open(page);

  const btn = page.locator('#install [data-os-panel="unix"] [data-copy]');
  await btn.click();
  await expect(btn.locator(".lbl")).toHaveText("Copied");
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
    "curl -fsSL https://orrery.kouji.dev/install.sh | sh",
  );
  await expect(btn.locator(".lbl")).toHaveText("Copy"); // back after 1.5 s
});

test("release lookup: the footer shows the latest tag", async ({ page }) => {
  await open(page);
  await expect(page.locator(".js-ver").first()).toHaveText("v9.9.9");
});

test("API failure: the footer stays on latest and the page still installs", async ({ page }) => {
  await open(page, { apiStatus: 403 });
  await expect(page.locator(".js-ver").first()).toHaveText("latest");
  await expect(page.locator('#install [data-os-panel="unix"] code')).toBeVisible();
});

test("ade.html: Download free links to the releases page, version in the footer", async ({ page }) => {
  await open(page, { path: "ade.html" });
  await expect(page.getByRole("link", { name: "Download free" }).first()).toHaveAttribute(
    "href",
    "https://github.com/kouji-dev/orrery-releases/releases/latest",
  );
  await expect(page.locator(".js-ver").first()).toHaveText("v9.9.9");
});

test("compare.html loads and shows the footer version", async ({ page }) => {
  await open(page, { path: "compare.html" });
  await expect(page.locator("h1")).toContainText("Orrery next to");
  await expect(page.locator(".js-ver").first()).toHaveText("v9.9.9");
});
