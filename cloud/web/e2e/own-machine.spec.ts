/**
 * Plan 10 (docs/plans/10-e2e-own-machine.md): your own computer through Orrery
 * Cloud, step by step as a person does it, against the real stack: a fresh
 * `orrery-cloud` (CLOUD_DEV, file database, the fake Hetzner), `orrery-relay`,
 * the dev server, and an `orrery` built from this checkout with
 * `--features providers`, installed into an isolated HOME by the real
 * `install.sh` from a local release (no internet).
 *
 *   ORRERY_OWN_MACHINE=1 pnpm -C cloud/web exec playwright test e2e/own-machine.spec.ts
 *   ORRERY_OWN_MACHINE=1 E2E_GEMINI=1 …   the one real-provider pass (key from .dev/secrets/gemini.env)
 *
 * A · own computer
 *   1 sign in by magic link; "Continue with GitHub" 303s to github.com with
 *     cloud/.env's client and our callback (skipped without GITHUB_*)
 *   2 Machines → Add a machine: the install command per OS, the join command,
 *     `orrery node up --install`; the install runs for real (install.sh, local
 *     release + manifest), the join runs exactly as shown, its code is approved
 *     on the page the printed link opens
 *   3 `orrery node up` (as shown, without `--install`: no login task in a test)
 *     → the walkthrough says online
 *   4 Agent defaults (provider, model, reasoning) saved in the UI reach the
 *     node's `~/.orrery/config.toml` and `orrery config explain`
 *   5 a session started from Cloud web answers there; a second browser on the
 *     same session sees the transcript, its message shows in the first, a
 *     consent answered in it settles in the first (fixture mode)
 * C · booked instance on the fake Hetzner: provisioning to "installing" (the
 *   server runs, its one-time join token issued). With `OWN_INSTANCE_BOOT=1`
 *   (Docker Desktop) the server boots for real: a systemd + cloud-init
 *   container runs the user data, installs a Linux `orrery` from a local https
 *   release, joins itself; the instance goes installing → joining → ready,
 *   shows online under Machines, and a session started on it from Cloud web
 *   answers (fixture provider, in a container from the stand-in image).
 *   Helpers: e2e/instance-boot.ts.
 *
 *   ORRERY_OWN_MACHINE=1 OWN_INSTANCE_BOOT=1 pnpm -C cloud/web exec playwright test e2e/own-machine.spec.ts
 *   (`OWN_LINUX_BIN=<linux orrery>` skips the Docker build.)
 *
 * The ADE as the second client is not driven here (plan 10 "The run" names the
 * CDP path; see the report).
 */
import type { ChildProcess } from "node:child_process";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { type Server, createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

import { type Browser, type BrowserContext, type Page, expect, test } from "@playwright/test";

import { fromEnvFile } from "../scripts/env-file.mjs";
import { type InstanceBoot, inServer, instanceBoot } from "./instance-boot";
import { MAGIC_LINK, REPO, WEB, binary, build, start, startServers, waitHttp } from "../scripts/stack.mjs";

const OWN = process.env["ORRERY_OWN_MACHINE"] === "1";
const GEMINI = process.env["E2E_GEMINI"] === "1";
/** C boots the instance for real (Docker). */
const BOOT = process.env["OWN_INSTANCE_BOOT"] === "1" && !GEMINI;
const STREAMS = join(REPO, "harness/clients/conformance/streams");
const PORTS = { webPort: Number(process.env["OWN_WEB_PORT"] ?? 4331), cloudPort: Number(process.env["OWN_CLOUD_PORT"] ?? 8807), relayPort: Number(process.env["OWN_RELAY_PORT"] ?? 8809) };
const WIN = process.platform === "win32";
const EXE = WIN ? ".exe" : "";
// Plan 10's model; `E2E_GEMINI_MODEL` when Google retires it for new keys
// (2026-10-16: "models/gemini-2.5-flash-lite is no longer available to new users").
const MODEL = process.env["E2E_GEMINI_MODEL"] ?? "gemini-2.5-flash-lite";
const MACHINE = "own-machine-e2e";

test.skip(!OWN, "set ORRERY_OWN_MACHINE=1 to run plan 10's end-to-end run");
test.describe.configure({ mode: "serial", timeout: 300_000 });
// The real-provider pass keeps no trace or screenshot: the key is typed into a page.
test.use({ trace: GEMINI ? "off" : "retain-on-failure", screenshot: "off" });

/** The Gemini key, read once, never printed. */
function geminiKey(): string {
  const file = join(REPO, ".dev/secrets/gemini.env");
  const m = /^\s*GEMINI_API_KEY\s*=\s*["']?([^"'\s]+)/m.exec(existsSync(file) ? readFileSync(file, "utf8") : "");
  if (!m) throw new Error(`E2E_GEMINI=1 needs GEMINI_API_KEY in ${file}`);
  return m[1]!;
}
const KEY = GEMINI ? geminiKey() : "";
const mask = (s: string) => (KEY ? s.split(KEY).join("••••") : s);

/** GitHub OAuth app from cloud/.env (the process env wins), if any. */
const GITHUB = (() => {
  const file = join(WEB, "..", ".env");
  const got = { ...(existsSync(file) ? fromEnvFile(readFileSync(file, "utf8"), {}) : {}) } as Record<string, string>;
  for (const k of ["GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET"]) if (process.env[k]) got[k] = process.env[k]!;
  return got["GITHUB_CLIENT_ID"] && got["GITHUB_CLIENT_SECRET"] ? { GITHUB_CLIENT_ID: got["GITHUB_CLIENT_ID"], GITHUB_CLIENT_SECRET: got["GITHUB_CLIENT_SECRET"] } : null;
})();

interface Stack {
  web: string;
  relay: string;
  cloud: string;
  tmp: string;
  home: string;
  ws: string;
  repo: string;
  /** The node's environment: its own HOME, never the person's. */
  env: Record<string, string>;
  /** `orrery` as install.sh put it, under the isolated HOME. */
  orrery?: string;
  log: string[];
  procs: ChildProcess[];
  stopServers: () => void;
  release: Server;
  releaseUrl: string;
  /** Signed in (A, the main browser). */
  ctx?: BrowserContext;
  page?: Page;
  sessionUrl?: string;
  nodeUp?: boolean;
  /** What each step found, printed at the end. */
  steps: string[];
}

let S: Stack;
/** C's Docker side, stopped in afterAll even when beforeAll failed half way. */
let boot: InstanceBoot | null = null;

function logLines(): string {
  return S.log.slice(-30).join("\n");
}

async function logLine(re: RegExp, from = 0, ms = 30_000): Promise<RegExpExecArray> {
  const until = Date.now() + ms;
  while (Date.now() < until) {
    for (let i = from; i < S.log.length; i += 1) {
      const m = re.exec(S.log[i]!);
      if (m) return m;
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`no log line matching ${re} in ${ms / 1000} s; last lines:\n${logLines()}`);
}

/** A one-file `.tar.gz` (ustar), as the release archives are. */
function tarGz(name: string, data: Buffer, mode = 0o755): Buffer {
  const h = Buffer.alloc(512, 0);
  const put = (s: string, off: number, len: number) => h.write(s.slice(0, len), off, "ascii");
  const oct = (n: number, len: number) => n.toString(8).padStart(len - 1, "0") + "\0";
  put(name, 0, 100);
  put(oct(mode, 8), 100, 8);
  put(oct(0, 8), 108, 8);
  put(oct(0, 8), 116, 8);
  put(oct(data.length, 12), 124, 12);
  put(oct(Math.floor(Date.now() / 1000), 12), 136, 12);
  h.fill(0x20, 148, 156);
  put("0", 156, 1);
  put("ustar\0", 257, 6);
  put("00", 263, 2);
  let sum = 0;
  for (const b of h) sum += b;
  put(sum.toString(8).padStart(6, "0") + "\0 ", 148, 8);
  const pad = Buffer.alloc((512 - (data.length % 512)) % 512, 0);
  return gzipSync(Buffer.concat([h, data, pad, Buffer.alloc(1024, 0)]));
}

/** This machine's release target, as install.sh detects it. */
function target(): string {
  if (WIN) return "x86_64-pc-windows-msvc";
  const arch = process.arch === "arm64" ? "aarch64" : "x86_64";
  return process.platform === "darwin" ? `${arch}-apple-darwin` : `${arch}-unknown-linux-musl`;
}

/** A POSIX shell: Git's bash on Windows (never WSL's `bash.exe`), `sh` elsewhere. */
function posixShell(): string {
  if (!WIN) return "sh";
  for (const p of [process.env["ORRERY_E2E_BASH"], "C:\\Program Files\\Git\\bin\\bash.exe", "C:\\Program Files\\Git\\usr\\bin\\bash.exe"]) if (p && existsSync(p)) return p;
  throw new Error("Git Bash not found: set ORRERY_E2E_BASH to its bash.exe");
}

/** `orrery …` as the person runs it: the installed binary, the node's HOME, in its workspace. */
function orrery(args: string[], opts: { input?: string } = {}) {
  const r = spawnSync(S.orrery!, args, { cwd: S.ws, env: { ...process.env, ...S.env }, encoding: "utf8", input: opts.input, timeout: 60_000 });
  return { code: r.status, out: mask(`${r.stdout ?? ""}${r.stderr ?? ""}`) };
}

/** Split a shown command line into words (no quoting in what Cloud shows). */
const words = (cmd: string) => cmd.trim().split(/\s+/);

test.beforeAll(async () => {
  test.setTimeout(900_000);
  if (!process.env["OWN_SKIP_BUILD"]) {
    build(["orrery-cloud", "orrery-relay"]);
    build(["orrery-cli"], { features: ["providers"] });
  }
  const tmp = mkdtempSync(join(tmpdir(), "orrery-own-"));
  // Copy the CLI at once: other worktrees build into the same target directory.
  const built = join(tmp, "built");
  mkdirSync(built, { recursive: true });
  copyFileSync(binary("orrery"), join(built, `orrery${EXE}`));
  const version = execFileSync(join(built, `orrery${EXE}`), ["--version"], { encoding: "utf8" });
  expect(version, "the CLI must be built with --features providers").toMatch(/features\s+.*anthropic/);

  const log: string[] = [];
  const onLine = (tag: string, line: string) => {
    const l = mask(line);
    log.push(`[${tag}] ${l}`);
    if (process.env["OWN_LOG"]) process.stdout.write(`[${tag}] ${l}\n`);
  };

  // A local release: install.sh, the manifest, the archive (http on loopback, which install.sh allows).
  const archive = tarGz(`orrery${EXE}`, readFileSync(join(built, `orrery${EXE}`)));
  const sha = createHash("sha256").update(archive).digest("hex");
  const archiveName = `orrery-0.0.0-e2e-${target()}.tar.gz`;
  let releaseUrl = "";
  // Windows: the .zip install.ps1 reads (Compress-Archive), with its own manifest.
  let winZip: { data: Buffer; sha: string } | null = null;
  if (WIN) {
    const stage = join(tmp, "winzip");
    mkdirSync(stage, { recursive: true });
    copyFileSync(join(built, "orrery.exe"), join(stage, "orrery.exe"));
    const zip = join(tmp, "orrery-win.zip");
    execFileSync("pwsh", ["-NoProfile", "-Command", `Compress-Archive -Path '${join(stage, "orrery.exe")}' -DestinationPath '${zip}'`], { stdio: "pipe" });
    const data = readFileSync(zip);
    winZip = { data, sha: createHash("sha256").update(data).digest("hex") };
  }
  const release = createServer((req, res) => {
    const path = (req.url ?? "/").split("?")[0];
    if (path === "/install.sh") return void res.writeHead(200, { "content-type": "text/plain" }).end(readFileSync(join(REPO, "landing/install.sh")));
    if (path === "/install.ps1") return void res.writeHead(200, { "content-type": "text/plain" }).end(readFileSync(join(REPO, "landing/install.ps1")));
    if (path === "/harness-latest-win.json" && winZip)
      return void res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ version: "0.0.0-e2e", targets: { "x86_64-pc-windows-msvc": { url: `${releaseUrl}/orrery-win.zip`, sha256: winZip.sha } } }));
    if (path === "/orrery-win.zip" && winZip) return void res.writeHead(200, { "content-type": "application/zip" }).end(winZip.data);
    if (path === "/harness-latest.json")
      return void res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ version: "0.0.0-e2e", targets: { [target()]: { url: `${releaseUrl}/${archiveName}`, sha256: sha } } }));
    if (path === `/${archiveName}`) return void res.writeHead(200, { "content-type": "application/gzip" }).end(archive);
    return void res.writeHead(404).end();
  });
  await new Promise<void>((r) => release.listen(0, "127.0.0.1", r));
  releaseUrl = `http://127.0.0.1:${(release.address() as { port: number }).port}`;

  // C · OWN_INSTANCE_BOOT: what a server boots against (Docker), before the cloud that points at it.
  if (BOOT) boot = await instanceBoot(tmp, (l) => onLine("boot", l));
  const servers = await startServers(
    {
      ...PORTS,
      dataDir: join(tmp, "cloud"),
      skipBuild: true,
      cloudEnv: {
        ...(GITHUB ?? {}),
        // C · instances on the in-process fake Hetzner: no charge, no VM; a container per server with OWN_INSTANCE_BOOT.
        CLOUD_PROVIDER: "fake-hetzner",
        FAKE_HETZNER_DIR: join(tmp, "fake-hetzner"),
        CLOUD_INSTALL_URL: `${releaseUrl}/install.sh`,
        ...(boot?.cloudEnv ?? {}),
      },
    },
    onLine,
  );
  const procs: ChildProcess[] = [...servers.procs];
  // A booted server reaches the web app (the cloud URL it joins) as host.docker.internal → this
  // machine's 127.0.0.1: `localhost` alone binds ::1 on Windows, and Vite checks the Host header.
  const listen = BOOT ? ["--host", "127.0.0.1", "--allowed-hosts"] : ["--host", "localhost"];
  const ng = start("web", process.execPath, [join(WEB, "node_modules/@angular/cli/bin/ng.js"), "serve", "--port", String(PORTS.webPort), ...listen], {
    cwd: WEB,
    env: { CLOUD_PORT: String(PORTS.cloudPort), RELAY_PORT: String(PORTS.relayPort) },
    onLine,
  });
  procs.push(ng);
  await waitHttp(servers.env.webUrl, 240_000);

  const home = join(tmp, "home");
  const ws = join(tmp, "ws");
  const repo = join(tmp, "repo");
  for (const d of [join(home, ".orrery"), join(home, "ProgramData"), ws, repo]) mkdirSync(d, { recursive: true });
  writeFileSync(join(repo, "README.md"), "# fixture repo\n");
  const git = (...args: string[]) => execFileSync("git", args, { cwd: repo, stdio: "pipe" });
  git("init", "-q", "-b", "main");
  git("-c", "user.email=e2e@example.com", "-c", "user.name=e2e", "add", ".");
  git("-c", "user.email=e2e@example.com", "-c", "user.name=e2e", "commit", "-q", "-m", "init");

  S = {
    web: servers.env.webUrl,
    relay: servers.env.relayUrl,
    cloud: servers.env.cloudUrl,
    tmp,
    home,
    ws,
    repo,
    env: {
      HOME: home,
      USERPROFILE: home,
      ProgramData: join(home, "ProgramData"),
      COMPUTERNAME: MACHINE,
      HOSTNAME: MACHINE,
      NO_COLOR: "1",
      // The provider's own variable must not leak in from the runner's shell.
      GEMINI_API_KEY: "",
    },
    log,
    procs,
    stopServers: servers.stop,
    release,
    releaseUrl,
    steps: [],
  };
});

test.afterAll(async () => {
  if (!S) {
    await boot?.stop();
    return;
  }
  // The node `node up` started: stopped by its own pidfile (never by name).
  if (S.nodeUp && S.orrery) {
    const down = orrery(["node", "down"]);
    S.steps.push(`node down: exit ${down.code}`);
  }
  await S.ctx?.close().catch(() => undefined);
  for (const p of S.procs) if (p.exitCode === null && !p.killed) p.kill();
  S.stopServers();
  await new Promise<void>((r) => S.release.close(() => r()));
  if (boot) {
    S.steps.push(...boot.notes);
    await boot.stop();
  }
  process.stdout.write(`\nplan 10 run (${GEMINI ? "Gemini" : "fixture"}):\n${S.steps.map((s) => `  ${s}`).join("\n")}\n`);
  await new Promise((r) => setTimeout(r, 800));
  if (process.env["OWN_KEEP"]) {
    process.stdout.write(`kept ${S.tmp}\n`);
    return;
  }
  try {
    rmSync(S.tmp, { recursive: true, force: true });
  } catch {
    /* a file still held; the OS cleans tmp */
  }
});

test("A1 · sign in: magic link; GitHub sign-in starts at github.com with this app's callback", async ({ browser }) => {
  const ctx = await browser.newContext();
  const page = await ctx.newPage();
  S.ctx = ctx;
  S.page = page;

  // GitHub: the start route sends the browser to github.com (not followed: that is the owner's account).
  if (GITHUB) {
    const r = await ctx.request.get(`${S.web}/api/v1/auth/github/start`, { maxRedirects: 0 });
    expect(r.status()).toBe(303);
    const to = new URL(r.headers()["location"] ?? "");
    expect(`${to.origin}${to.pathname}`).toBe("https://github.com/login/oauth/authorize");
    expect(to.searchParams.get("client_id")).toBe(GITHUB.GITHUB_CLIENT_ID);
    expect(to.searchParams.get("redirect_uri")).toBe(`${S.web}/api/v1/auth/github/callback`);
    expect(to.searchParams.get("state")).toMatch(/^ocs_/);
    S.steps.push("A1 GitHub start: 303 → github.com, configured client, callback /api/v1/auth/github/callback: pass");
  } else {
    S.steps.push("A1 GitHub start: skipped (no GITHUB_* in cloud/.env)");
  }

  await page.goto(`${S.web}/machines`);
  await expect(page).toHaveURL(/\/sign-in/);
  const mark = S.log.length;
  await page.getByLabel("Email").fill("owner-e2e@example.com");
  await page.getByRole("button", { name: "Email me a sign-in link" }).click();
  await expect(page.getByRole("heading", { name: "Check your inbox" })).toBeVisible();
  await page.goto((await logLine(MAGIC_LINK, mark))[1]!);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(/\/machines$/);
  await expect(page.locator("#main").getByText("No machines yet.")).toBeVisible();
  S.steps.push("A1 magic-link sign-in: pass");

  if (!GEMINI) {
    // The fixture's second turn commits: ask first, so a consent is there to answer.
    const csrf = (await ctx.cookies()).find((c) => c.name === "orrery_csrf")?.value ?? "";
    const put = await ctx.request.put(`${S.web}/api/v1/config`, { data: { keys: [{ key: "permissions.ask", value: ["tool(git.commit)"] }] }, headers: { "X-CSRF-Token": csrf } });
    expect(put.status(), await put.text()).toBe(200);
  }
});

test("A2w · Windows: the shown install.ps1 command runs for real against a local release, isolated", async () => {
  test.skip(!WIN, "install.ps1 is the Windows path");
  const realHome = process.env["USERPROFILE"] ?? "";
  const userPath = () => execFileSync("pwsh", ["-NoProfile", "-Command", "[Environment]::GetEnvironmentVariable('Path','User')"], { encoding: "utf8" });
  const realBin = join(realHome, ".orrery", "bin", "orrery.exe");
  const before = { path: userPath(), bin: existsSync(realBin) ? statSync(realBin).mtimeMs : null };

  const dir = join(S.home, "winbin");
  let out = "";
  const iex = `irm ${S.releaseUrl}/install.ps1 | iex`;
  const proc = start("install-ps1", "pwsh", ["-NoProfile", "-NonInteractive", "-Command", iex], {
    cwd: S.ws,
    env: { ...S.env, ORRERY_MANIFEST_URL: `${S.releaseUrl}/harness-latest-win.json`, ORRERY_INSTALL_DIR: dir, ORRERY_NO_PATH: "1" },
    onLine: (t, l) => {
      out += `${l}
`;
      S.log.push(`[${t}] ${l}`);
    },
  });
  S.procs.push(proc);
  const code = await new Promise<number | null>((r) => (proc.exitCode !== null ? r(proc.exitCode) : proc.on("exit", r)));
  expect(code, out).toBe(0);
  expect(out).toContain("downloading orrery 0.0.0-e2e");
  expect(out).toContain("installed");
  expect(out).toContain("your PATH is untouched");
  const exe = join(dir, "orrery.exe");
  expect(existsSync(exe), out).toBe(true);
  const v = spawnSync(exe, ["--version"], { encoding: "utf8", env: { ...process.env, ...S.env } });
  expect(v.status, v.stderr).toBe(0);
  expect(v.stdout).toMatch(/orrery/i);
  // The real machine is as it was.
  expect(userPath()).toBe(before.path);
  expect(existsSync(realBin) ? statSync(realBin).mtimeMs : null).toBe(before.bin);
  S.steps.push("A2w install.ps1 (irm | iex, local zip + manifest, sha256 checked) → orrery.exe runs --version; user PATH and real ~/.orrery/bin untouched: pass");
});

test("A2–A3 · Add a machine: install for real, join as shown, approve on the page the link opens, node up → online", async () => {
  const page = S.page!;
  await page.getByRole("group", { name: "Actions" }).getByLabel("Add a machine").click();
  await expect(page).toHaveURL(/\/add$/);
  const card = page.getByRole("region", { name: "Connect a computer" });
  const os = card.getByRole("tablist", { name: "Operating system" });
  const install = card.getByTestId("install-command");
  const shownText = async (testId: string) => (await card.getByTestId(testId).locator(".cmd-text").innerText()).trim();

  // (a) the install command per OS, from a release (a local Cloud opens on a build of the checkout).
  await card.getByRole("tablist", { name: "Install from" }).getByRole("tab", { name: "From a release" }).click();
  const installText = install.locator(".cmd-text");
  await os.getByRole("tab", { name: "Windows" }).click();
  await expect(installText).toHaveText("irm https://orrery.kouji.dev/install.ps1 | iex");
  await os.getByRole("tab", { name: "macOS" }).click();
  await expect(installText).toHaveText("curl -fsSL https://orrery.kouji.dev/install.sh | sh");
  await os.getByRole("tab", { name: "Linux" }).click();
  await expect(installText).toHaveText("curl -fsSL https://orrery.kouji.dev/install.sh | sh");
  const installShown = await shownText("install-command");
  await expect(install.getByRole("button", { name: /Copy the Linux install command/ })).toBeVisible();
  // (b) the join, naming the relay and this app as the cloud; then the node.
  const joinShown = await shownText("join-command");
  expect(joinShown).toBe(`orrery node join ws://127.0.0.1:${PORTS.relayPort} --cloud ${S.web}`);
  const upShown = await shownText("up-command");
  expect(upShown).toBe("orrery node up --install");
  S.steps.push(`A2 walkthrough shows: install (Windows/macOS/Linux), "${joinShown}", "${upShown}": pass`);

  // Install, for real: the shown POSIX command against a local mirror of the
  // landing site (install.sh honours ORRERY_MANIFEST_URL; loopback http is
  // allowed). The PowerShell form is run by A2w.
  const localInstall = installShown.replace("https://orrery.kouji.dev", S.releaseUrl).replace(/\|\s*sh$/, `| ORRERY_MANIFEST_URL=${S.releaseUrl}/harness-latest.json sh`);
  // Not spawnSync: the release server runs in this process and must answer.
  let instOut = "";
  const instProc = start("install", posixShell(), ["-c", localInstall], { cwd: S.ws, env: S.env, onLine: (t, l) => { instOut += `${l}\n`;
      S.log.push(`[${t}] ${l}`);
    },
  });
  S.procs.push(instProc);
  const instCode = await new Promise<number | null>((r) => (instProc.exitCode !== null ? r(instProc.exitCode) : instProc.on("exit", r)));
  expect(instCode, instOut).toBe(0);
  expect(instOut).toContain("installed");
  const installed = join(S.home, ".orrery", "bin", `orrery${EXE}`);
  expect(existsSync(installed), instOut).toBe(true);
  S.orrery = installed;
  S.steps.push(`A2 install.sh from a local release (${(statSync(installed).size / 1e6).toFixed(0)} MB, sha256 checked) → ~/.orrery/bin/orrery${EXE}: pass`);

  for (const dir of [S.ws, S.repo]) expect(orrery(["trust", "grant", dir]).code).toBe(0);

  // Join, exactly as shown: it prints a code and a link.
  const [bin, ...args] = words(joinShown);
  expect(bin).toBe("orrery");
  let joinOut = "";
  const joiner = start("join", S.orrery, args, {
    cwd: S.ws,
    env: S.env,
    onLine: (t, l) => {
      joinOut += mask(l) + "\n";
      S.log.push(`[${t}] ${mask(l)}`);
    },
  });
  S.procs.push(joiner);
  await expect.poll(() => /open\s+(\S+\/pair\?code=\S+)/.exec(joinOut)?.[1] ?? "", { timeout: 30_000, message: joinOut }).not.toBe("");
  const link = /open\s+(\S+\/pair\?code=\S+)/.exec(joinOut)![1]!;
  const code = /approve the code ([A-Z0-9]{4}-[A-Z0-9]{4})/.exec(joinOut)?.[1];
  expect(link).toContain(`code=${code}`);

  // The link opens the approval page (another tab, as a browser would).
  const approve = await S.ctx!.newPage();
  await approve.goto(link);
  await expect(approve.getByText("A machine wants to join your account")).toBeVisible();
  await expect(approve.getByText(MACHINE)).toBeVisible();
  await approve.getByRole("button", { name: "Approve" }).click();
  await expect(approve.getByText("is paired")).toBeVisible();
  await approve.close();
  const joined = await new Promise<number | null>((r) => (joiner.exitCode !== null ? r(joiner.exitCode) : joiner.on("exit", r)));
  expect(joined, joinOut).toBe(0);
  expect(joinOut).toContain("joined as machine");
  S.steps.push(`A2 join as shown, code ${code} approved on ${new URL(link).pathname}: pass`);

  // The walkthrough noticed: paired, waiting, with what to do when it does not come.
  const status = card.getByRole("status", { name: "Connection" });
  await expect(status).toContainText(`${MACHINE} is paired. Waiting for it to come online`, { timeout: 15_000 });
  await expect(status).toContainText("Not coming online?");
  S.steps.push("A2 walkthrough: paired → waiting, help line shown: pass");

  // Start the node as shown, without `--install` (no login task in a test);
  // the fixture mode adds the fixture provider's turns.
  const [upBin, ...upArgs] = words(upShown);
  expect(upBin).toBe("orrery");
  expect(upArgs).toEqual(["node", "up", "--install"]);
  const text = join(STREAMS, "text-turn.jsonl");
  const commit = join(S.tmp, "commit.jsonl");
  const call = "0192f3a0-0000-7000-8000-0000000000d1";
  writeFileSync(
    commit,
    [
      { t: "started", id: "msg_commit" },
      { t: "text-delta", text: "I will commit the notes." },
      { t: "tool-use-start", call, name: "git.commit" },
      { t: "tool-use-delta", call, json_fragment: JSON.stringify({ message: "add notes", paths: ["notes.md"] }) },
      { t: "tool-use-end", call },
      { t: "done", stop: "tool-use" },
    ]
      .map((l) => JSON.stringify(l))
      .join("\n") + "\n",
  );
  const fixtures = GEMINI ? [] : [text, commit, text, text, text, text].flatMap((f) => ["--provider", `fixture:${f}`]);
  const up = orrery([...fixtures, ...upArgs.filter((a) => a !== "--install")]);
  expect(up.code, up.out).toBe(0);
  S.nodeUp = true;
  await expect(status).toContainText(`${MACHINE} is online`, { timeout: 90_000 });
  await expect(status.getByRole("button", { name: "New session on it" })).toBeVisible();
  const st = orrery(["--json", "node", "status"]);
  expect(st.out).toContain('"running":true');
  S.steps.push("A3 `orrery node up` (as shown, minus --install) → walkthrough says online: pass");
});

test("A4 · Agent defaults set in Cloud reach the node's config", async () => {
  const page = S.page!;
  const config = join(S.home, ".orrery", "config.toml");

  if (GEMINI) {
    // The key, set once in Cloud (decision 0007): typed, never shown back in full.
    await page.goto(`${S.web}/extensions?machine=__user__&tab=providers`);
    const row = page.locator('[data-provider="gemini"]');
    await row.getByRole("button", { name: "Configure" }).click();
    const key = row.locator("#pk-gemini input, input#pk-gemini").first();
    await key.fill(KEY);
    await expect(key).toHaveAttribute("type", "password");
    await row.locator("#pm-gemini").fill(MODEL);
    await row.getByRole("button", { name: /Save in Orrery Cloud/ }).click();
    await expect(row).toContainText("set in Orrery Cloud", { timeout: 15_000 });
    await expect(row).not.toContainText(KEY);
  }

  await page.goto(`${S.web}/extensions?machine=__user__&tab=agents`);
  const group = page.getByRole("group", { name: "Agent defaults" });
  const pending = page.getByRole("complementary", { name: "Pending change" });
  await expect(group).toContainText("providers.default");
  await group.getByLabel("Default provider").click();
  await page.getByRole("option", { name: "gemini" }).click();
  await group.getByLabel("Default model").fill(MODEL);
  await group.getByLabel("Reasoning effort").click();
  await page.getByRole("option", { name: "off" }).click();
  // The Gemini pass saved the model with the key already: no change to it here.
  await expect(group.getByLabel("Default model")).toHaveValue(MODEL);
  await expect(pending.locator(".o-diff__line")).toContainText(GEMINI ? ['+default = "gemini"', '+reasoning = "off"'] : ['+default = "gemini"', `+model = "${MODEL}"`, '+reasoning = "off"']);
  await pending.getByRole("button", { name: /^Save to / }).click();
  await expect(pending).toContainText("No unsaved changes", { timeout: 15_000 });
  S.steps.push("A4 Agent defaults saved in the UI (gemini, gemini-2.5-flash-lite, reasoning off): pass");

  // The cloud hints the node through the relay; it fetches and writes its user layer.
  await expect
    .poll(() => (existsSync(config) ? readFileSync(config, "utf8") : ""), { timeout: 60_000, message: `${config} never got the defaults` })
    .toMatch(/default\s*=\s*"gemini"/);
  const toml = readFileSync(config, "utf8");
  expect(toml).toMatch(new RegExp(`model\\s*=\\s*"${MODEL}"`));
  expect(toml).toMatch(/reasoning\s*=\s*"off"/);
  const explain = orrery(["config", "explain", "providers.default"]);
  expect(explain.code, explain.out).toBe(0);
  expect(explain.out).toContain("gemini");
  const explainModel = orrery(["config", "explain", "providers.gemini.model"]);
  expect(explainModel.out).toContain(MODEL);
  S.steps.push(`A4 node received them: config.toml has default/model/reasoning; \`orrery config explain providers.default\` → gemini: pass`);
  if (GEMINI && process.env["OWN_NO_RESTART"] !== "1") {
    // A node started with no provider does not take one delivered later (reported):
    // restart it, as `orrery node join` itself advises after a change.
    expect(orrery(["node", "down"]).code).toBe(0);
    const up = orrery(["node", "up"]);
    expect(up.code, up.out).toBe(0);
    await expect.poll(async () => {
      const r = await S.ctx!.request.get(`${S.web}/api/v1/machines`);
      return ((await r.json()) as { machines: { presence: string }[] }).machines[0]?.presence;
    }, { timeout: 60_000 }).not.toBe("offline");
    S.steps.push("A4 node restarted (node down && node up) to take the delivered provider");
  }
});

/** A second browser on the same account (the first one's cookies). */
async function secondClient(browser: Browser): Promise<Page> {
  const ctx = await browser.newContext({ storageState: await S.ctx!.storageState() });
  return ctx.newPage();
}

test("A5 · a session from Cloud web answers; a second client sees it, writes in it, answers its consent", async ({ browser }) => {
  const a = S.page!;
  // The answer is not in the prompt (case-sensitive), so the prompt's echo cannot pass for it.
  const first = GEMINI ? "Reply with the word pong in capital letters and nothing else." : "What is in here?";
  const firstReply = GEMINI ? /PONG/ : /three crates: proto, provider and kernel\./;
  /** The reply, or the turn's failure said at once (a refused model, a bad key). */
  const replied = async (t: ReturnType<Page["getByRole"]>, re: RegExp, ms: number) => {
    await expect
      .poll(async () => {
        const text = await t.innerText();
        const failed = /turn failed: .*|no longer available.*/.exec(text);
        if (failed) throw new Error(mask(failed[0]));
        return re.test(text);
      }, { timeout: ms, intervals: [500] })
      .toBe(true);
  };

  await a.goto(`${S.web}/machines`);
  await a.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = a.getByRole("dialog", { name: "New session" });
  await dialog.locator("#ns-repo").fill(S.repo);
  await dialog.getByRole("radio", { name: new RegExp(MACHINE) }).first().click();
  await dialog.locator("textarea").fill(first);
  await dialog.getByRole("button", { name: "Start session" }).click();
  await expect(a).toHaveURL(/\/sessions\/[^/]+\/[^/?]+$/, { timeout: 15_000 });
  S.sessionUrl = a.url();
  const ta = a.getByRole("log", { name: "Transcript" });
  try {
    await replied(ta, firstReply, 120_000);
  } catch (e) {
    // What the screen asks instead (a question the page could not draw, an error).
    S.steps.push(`A5 FAILED; the session page reads:
${mask(await a.locator("#main").innerText()).slice(0, 2000)}
node log tail:
${mask(existsSync(join(S.home, ".orrery/node/node.log")) ? readFileSync(join(S.home, ".orrery/node/node.log"), "utf8").slice(-3000) : "(none)")}`);
    throw e;
  }
  S.steps.push(`A5 session started from Cloud on ${MACHINE}; reply streamed in Cloud web: pass`);

  // B: the same session in another browser.
  const b = await secondClient(browser);
  await b.goto(S.sessionUrl);
  const tb = b.getByRole("log", { name: "Transcript" });
  await expect(tb).toContainText(first, { timeout: 60_000 });
  await expect(tb).toContainText(firstReply, { timeout: 60_000 });
  S.steps.push("A5 second web client: same transcript: pass");

  // A message from B shows in A.
  const second = GEMINI ? "Reply with the word ping in capital letters and nothing else." : "Commit the notes.";
  const input = b.getByRole("textbox", { name: "Message" });
  await input.fill(second);
  await input.press("Enter");
  await expect(ta.getByRole("article", { name: "You" }).last()).toContainText(second, { timeout: 30_000 });
  if (GEMINI) {
    await replied(ta, /PING/, 120_000);
    await expect(tb).toContainText(/PING/, { timeout: 30_000 });
  } else {
    await expect(ta).toContainText("I will commit the notes.", { timeout: 60_000 });
    // The consent shows in both; answered in B, it settles in A.
    const consentA = a.locator('[aria-label="Permission request"]').first();
    const consentB = b.locator('[aria-label="Permission request"]').first();
    await expect(consentA).toBeVisible({ timeout: 30_000 });
    await expect(consentB).toBeVisible({ timeout: 30_000 });
    await consentB.getByRole("button", { name: "Deny" }).click();
    await expect(a.locator('[aria-label="Permission request"]').getByRole("button", { name: "Deny" })).toHaveCount(0, { timeout: 30_000 });
    await expect(ta.getByText("three crates: proto, provider and kernel.")).toHaveCount(2, { timeout: 60_000 });
    S.steps.push("A5 consent answered in B settled in A, the turn went on: pass");
  }
  S.steps.push("A5 message from B shown in A: pass");

  // What the session cost, as Cloud has it.
  const [, machineId, sessionId] = /\/sessions\/([^/]+)\/([^/?]+)$/.exec(S.sessionUrl)!;
  // The node reports them with its heartbeat: wait a little for the second turn, never fail on it.
  await expect
    .poll(async () => {
      const r = await S.ctx!.request.get(`${S.web}/api/v1/sessions/${machineId}/${sessionId}/metrics`);
      return r.ok() ? (((await r.json()) as { turns: number | null }).turns ?? 0) : 0;
    }, { timeout: 30_000 })
    .toBeGreaterThanOrEqual(2)
    .catch(() => undefined);
  const m = (await (await S.ctx!.request.get(`${S.web}/api/v1/sessions/${machineId}/${sessionId}/metrics`)).json()) as { turns: number | null; tokens: { input: number | null; output: number | null }; cost_usd: number | null };
  S.steps.push(`A5 metrics: ${m.turns} turns, ${m.tokens.input ?? "?"} in / ${m.tokens.output ?? "?"} out tokens, $${m.cost_usd ?? "?"}`);
  await b.context().close();
});

test("C · book an instance on the fake Hetzner: provisioning, then (OWN_INSTANCE_BOOT) it boots, joins itself, is online and runs a session", async ({ browser }) => {
  test.skip(GEMINI, "the instance path does not depend on the provider: fixture pass only");
  if (BOOT) test.setTimeout(1_500_000);
  if (!S.page) {
    // Run alone (`-g "C ·"`): sign in as A1 does.
    const ctx = await browser.newContext();
    S.ctx = ctx;
    S.page = await ctx.newPage();
    await S.page.goto(`${S.web}/sign-in`);
    const mark = S.log.length;
    await S.page.getByLabel("Email").fill("owner-e2e@example.com");
    await S.page.getByRole("button", { name: "Email me a sign-in link" }).click();
    await S.page.goto((await logLine(MAGIC_LINK, mark))[1]!);
    await S.page.getByRole("button", { name: "Sign in" }).click();
    await expect(S.page).toHaveURL(/\/machines$/);
  }
  const page = S.page!;
  await page.goto(`${S.web}/add`);
  const card = page.getByRole("region", { name: "Create an instance" });
  await card.getByRole("radio").first().click();
  const name = await page.locator("#i-name").inputValue();
  await card.getByRole("button", { name: new RegExp(`^Create ${name}`) }).click();
  const steps = card.getByRole("list", { name: "Provisioning" }).locator("li");
  await expect(steps).toHaveCount(5);
  // Created at the fake Hetzner, then "Install orrery and Docker": the server
  // runs with its user data, the one-time join token in it.
  await expect(steps.nth(0)).toHaveAttribute("data-state", "done", { timeout: 60_000 });
  await expect(steps.nth(1)).toHaveAttribute("data-state", "now");
  type Inst = { id: string; name: string; state: string; provider_server_id: string | null; machine_id: string | null; failure: string | null; steps?: { state: string }[] };
  const list = (await (await S.ctx!.request.get(`${S.web}/api/v1/instances`)).json()) as { instances: Inst[] };
  const inst = list.instances.find((i) => i.name === name);
  expect(inst?.state).toBe("installing");
  expect(inst?.provider_server_id).toBeTruthy();
  if (!BOOT) {
    S.steps.push(`C instance ${name} at the fake Hetzner: created → installing (join token issued); boot + self-join not run (OWN_INSTANCE_BOOT=1, Docker)`);
    return;
  }
  S.steps.push(`C instance ${name}: created → installing (join token issued): pass`);

  // The server boots: a container of the cloud-init image running the user data.
  const t0 = Date.now();
  let container = "";
  await expect
    .poll(
      () => {
        const ids = execFileSync("docker", ["ps", "--filter", `label=${boot!.label}`, "--filter", `label=orrery.fake-hetzner.server=${inst!.provider_server_id}`, "--format", "{{.Names}}"], { encoding: "utf8" });
        return (container = ids.trim().split(/\s+/)[0] ?? "");
      },
      { timeout: 120_000, message: "the fake Hetzner never booted the server" },
    )
    .not.toBe("");
  S.steps.push(`C the fake Hetzner booted server ${inst!.provider_server_id} as container ${container}`);

  // installing → joining → ready, as the page shows it; every state the API passes through recorded.
  const seen: string[] = [];
  const cur = async () => {
    const v = (await (await S.ctx!.request.get(`${S.web}/api/v1/instances/${inst!.id}`)).json()) as Inst;
    if (v.state && seen.at(-1) !== v.state) seen.push(v.state);
    return v;
  };
  try {
    await expect
      .poll(
        async () => {
          const v = await cur();
          if (v.state === "failed") throw new Error(`instance failed: ${v.failure}`);
          return v.state;
        },
        { timeout: 1_200_000, intervals: [3000] },
      )
      .toBe("ready");
  } catch (e) {
    const ci = inServer(container, ["sh", "-c", "cloud-init status --long; tail -n 60 /var/log/cloud-init-output.log; journalctl -u orrery-node -n 40 --no-pager"]);
    S.steps.push(`C FAILED waiting for ready (seen ${seen.join(" → ")}); the server says:\n${ci.out.slice(-4000)}`);
    throw e;
  }
  const v = await cur();
  const recorded = (v.steps ?? []).map((x) => x.state);
  const path = recorded.length ? recorded : seen;
  expect(path, `steps ${recorded.join(" → ")}; seen ${seen.join(" → ")}`).toEqual(expect.arrayContaining(["installing", "joining", "ready"]));
  for (let i = 0; i < 5; i += 1) await expect(steps.nth(i)).toHaveAttribute("data-state", "done", { timeout: 30_000 });
  await expect(card.getByRole("button", { name: `Open ${name}` })).toBeVisible();
  S.steps.push(`C booted, installed and joined itself: ${path.join(" → ")} in ${((Date.now() - t0) / 1000).toFixed(0)} s; the page's five steps done: pass`);
  // The node is online before cloud-init's last stage has closed: wait for it.
  const ci = inServer(container, ["cloud-init", "status", "--wait", "--long"]);
  expect(ci.out, ci.out).toContain("status: done");
  const unit = inServer(container, ["systemctl", "is-active", "orrery-node"]);
  expect(unit.out.trim(), unit.out).toBe("active");
  expect(inServer(container, ["test", "-e", "/etc/orrery/join.env"]).code, "the join file is shredded after the join").not.toBe(0);
  S.steps.push("C on the server: cloud-init done, orrery-node active (systemd), join file gone: pass");

  // Listed under Machines, online.
  const mid = v.machine_id!;
  expect(mid).toBeTruthy();
  await page.goto(`${S.web}/machines`);
  const row = page.locator(".mc-name", { hasText: name }).first();
  await expect(row).toBeVisible({ timeout: 30_000 });
  await expect(row.locator(".mc-state")).not.toHaveAttribute("data-state", "offline", { timeout: 60_000 });
  const presence = await row.locator(".mc-state").getAttribute("data-state");
  S.steps.push(`C Machines lists ${name} with presence "${presence}" (${(await row.locator(".mc-state").innerText()).trim()}): pass`);

  // A session on it: the fixture provider set in Cloud for this machine only, a repository on the server.
  const csrf =
    (await S.ctx!.cookies()).find((c) => c.name === "orrery_csrf")?.value ?? ((await (await S.ctx!.request.get(`${S.web}/api/v1/csrf`)).json()) as { token: string }).token;
  const put = await S.ctx!.request.put(`${S.web}/api/v1/machines/${mid}/config`, {
    headers: { "X-CSRF-Token": csrf },
    data: {
      keys: [
        { key: "providers.default", value: "e2efx" },
        { key: "providers.e2efx.kind", value: "fixture" },
        { key: "providers.e2efx.path", value: "/work/.fixture/text-turn.jsonl" },
      ],
    },
  });
  expect(put.status(), await put.text()).toBe(200);
  await expect
    .poll(() => inServer(container, ["cat", "/root/.orrery/config.toml"]).out, { timeout: 60_000, message: "the instance never got its provider" })
    .toMatch(/default\s*=\s*"e2efx"/);
  const repo = inServer(
    container,
    ["sh", "-c", "set -e; rm -rf /root/ws; git init -q -b main /root/ws; cd /root/ws; git config user.email e2e@example.com; git config user.name e2e; mkdir .fixture; cat > .fixture/text-turn.jsonl; echo '# instance' > README.md; git add -A; git commit -q -m first"],
    readFileSync(join(STREAMS, "text-turn.jsonl"), "utf8"),
  );
  expect(repo.code, repo.out).toBe(0);
  S.steps.push("C fixture provider set in Cloud for the instance reached its config.toml; repository /root/ws on it: pass");

  await page.locator(".top-actions").getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New session" });
  await dialog.locator("#ns-repo").fill("/root/ws");
  await dialog.getByRole("radio", { name: new RegExp(name) }).first().click();
  await dialog.locator("textarea").fill("What is in here?");
  await dialog.getByRole("button", { name: "Start session" }).click();
  await expect(page).toHaveURL(new RegExp(`/sessions/${mid}/[^/?]+$`), { timeout: 30_000 });
  const transcript = page.getByRole("log", { name: "Transcript" });
  try {
    await expect(transcript).toContainText("three crates: proto, provider and kernel.", { timeout: 420_000 });
  } catch (e) {
    const j = inServer(container, ["sh", "-c", "docker ps -a; journalctl -u orrery-node -n 60 --no-pager"]);
    S.steps.push(`C session FAILED; the page reads:\n${(await page.locator("#main").innerText()).slice(0, 1500)}\nserver:\n${j.out.slice(-3000)}`);
    throw e;
  }
  const sid = /\/sessions\/[^/]+\/([^/?]+)$/.exec(page.url())![1]!;
  const ctr = inServer(container, ["docker", "inspect", "-f", "{{.State.Running}} {{.Config.Image}}", `orrery-${sid}`]);
  S.steps.push(`C session from Cloud web on ${name} answered (fixture); its container on the server: ${ctr.out.trim()}: pass`);
});
