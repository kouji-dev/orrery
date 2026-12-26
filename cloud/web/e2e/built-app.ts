/**
 * The production build, served as Caddy serves it (a file, else index.html),
 * for the specs only the built app can prove: the service worker, lazy chunks.
 * `OFFLINE_E2E_NO_BUILD=1` reuses an existing `dist/` (`pnpm gate` sets it, having just built).
 */
import { execSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";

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

export interface BuiltApp {
  base: string;
  /** Answer everything with 502, as Caddy does while the server restarts. */
  down(on: boolean): void;
  close(): Promise<void>;
}

export async function serveBuiltApp(): Promise<BuiltApp> {
  if (process.env["OFFLINE_E2E_NO_BUILD"] !== "1" || !existsSync(join(DIST, "index.html"))) {
    execSync("pnpm exec ng build", { cwd: WEB, stdio: "ignore" });
  }
  let bad = false;
  const server = createServer((req, res) => {
    if (bad) {
      res.writeHead(502, { "Content-Type": "text/html; charset=utf-8" });
      res.end("<!doctype html><title>502</title>Bad gateway");
      return;
    }
    const path = decodeURIComponent(new URL(req.url ?? "/", "http://x").pathname);
    let file = normalize(join(DIST, path));
    if (!file.startsWith(DIST) || !existsSync(file) || statSync(file).isDirectory()) file = join(DIST, "index.html");
    res.writeHead(200, { "Content-Type": TYPES[extname(file)] ?? "application/octet-stream", "Cache-Control": "no-cache" });
    res.end(readFileSync(file));
  });
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  return {
    base: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    down: (on) => {
      bad = on;
    },
    close: () =>
      new Promise<void>((r) => {
        server.close(() => r());
        server.closeAllConnections();
      }),
  };
}
