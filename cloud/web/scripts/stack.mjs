// The real Orrery Cloud stack for development and the real-stack e2e:
// `orrery-cloud` (file database, dev settings), `orrery-relay` on localhost,
// and, for the e2e, an `orrery` node joined to them with the fixture provider.
//
// Every process is started here and stopped by its own handle, never by name
// (the harness CLI's image name is the installed Orrery app's too).

import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
export const WEB = resolve(here, "..");
export const REPO = resolve(WEB, "../..");
const EXE = process.platform === "win32" ? ".exe" : "";

/** The dev settings of cloud/README.md ("Locally, for development"), on the given ports. */
export function stackEnv({ webPort = 4310, cloudPort = 8787, relayPort = 8790, dataDir = join(WEB, ".dev"), webHost = "localhost" } = {}) {
  const relayToken = "dev-relay-token";
  return {
    webUrl: `http://${webHost}:${webPort}`,
    cloudUrl: `http://127.0.0.1:${cloudPort}`,
    relayUrl: `http://127.0.0.1:${relayPort}`,
    relayToken,
    dataDir,
    ports: { web: webPort, cloud: cloudPort, relay: relayPort },
    cloud: {
      CLOUD_DEV: "1",
      CLOUD_BIND: `127.0.0.1:${cloudPort}`,
      // Links, redirects and pairing URLs land on the web app, which proxies /api to the server.
      CLOUD_BASE_URL: `http://${webHost}:${webPort}`,
      CLOUD_DATABASE_URL: join(dataDir, "orrery-cloud.db"),
      RELAY_TOKEN: relayToken,
      CLOUD_RELAY_URL: `ws://127.0.0.1:${relayPort}`,
      CLOUD_RELAY_HTTP_URL: `http://127.0.0.1:${relayPort}`,
      RUST_LOG: "orrery_cloud=info,info",
      NO_COLOR: "1",
    },
  };
}

/** Where cargo puts binaries (honours `CARGO_TARGET_DIR`). */
export function targetDir() {
  if (process.env.CARGO_TARGET_DIR) return process.env.CARGO_TARGET_DIR;
  const r = spawnSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], { cwd: REPO, encoding: "utf8", maxBuffer: 64 << 20 });
  if (r.status !== 0) throw new Error(`cargo metadata failed: ${r.stderr}`);
  return JSON.parse(r.stdout).target_directory;
}

/**
 * `cargo build -p …` for the packages, printing cargo's own progress.
 * `features` apply to the packages named (build one package per call when
 * they differ: `-p a -p b --features x` does not reach every package).
 */
export function build(packages, { quiet = false, features = [] } = {}) {
  const args = ["build", ...packages.flatMap((p) => ["-p", p]), ...(features.length ? ["--features", features.join(",")] : [])];
  const r = spawnSync("cargo", args, { cwd: REPO, stdio: quiet ? "pipe" : "inherit", encoding: "utf8" });
  if (r.status !== 0) throw new Error(`cargo ${args.join(" ")} failed${quiet ? `:\n${r.stderr}` : ""}`);
}

export function binary(name) {
  return join(targetDir(), "debug", name + EXE);
}

/**
 * A copy of the harness CLI under another name: `orrery.exe` is also the
 * installed Orrery app's image name, so a copy keeps the two apart in any
 * process list.
 */
export function orreryCopy(dir) {
  return privateCopy("orrery", dir, "orrery-webstack");
}

/**
 * Run a copy, never the shared target's own file: a running exe is locked on
 * Windows, and other worktrees build into the same target directory.
 */
export function privateCopy(name, dir, as = name) {
  mkdirSync(dir, { recursive: true });
  const to = join(dir, `${as}${EXE}`);
  copyFileSync(binary(name), to);
  return to;
}

const ANSI = /\u001b\[[0-9;]*m/g;

/** Start one process; lines go to `onLine(tag, line)`. */
export function start(tag, cmd, args, { env = {}, cwd = REPO, onLine = (t, l) => process.stdout.write(`[${t}] ${l}\n`) } = {}) {
  const child = spawn(cmd, args, { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"], windowsHide: true });
  for (const stream of [child.stdout, child.stderr]) {
    let buf = "";
    stream.setEncoding("utf8");
    stream.on("data", (chunk) => {
      buf += chunk;
      let i;
      while ((i = buf.indexOf("\n")) >= 0) {
        onLine(tag, buf.slice(0, i).replace(/\r$/, "").replace(ANSI, ""));
        buf = buf.slice(i + 1);
      }
    });
  }
  return child;
}

/** Poll `url` until it answers 2xx. */
export async function waitHttp(url, ms = 60_000) {
  const until = Date.now() + ms;
  let last = "";
  while (Date.now() < until) {
    try {
      const r = await fetch(url);
      if (r.ok) return;
      last = `HTTP ${r.status}`;
    } catch (e) {
      last = String(e);
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`${url} did not come up in ${ms / 1000} s (${last})`);
}

/** The sign-in link the dev log mailer prints. */
export const MAGIC_LINK = /(https?:\/\/[^\s"']+\/api\/v1\/auth\/magic\/verify\?token=[^\s"'\\]+)/;

/** Start the server and the relay (built first). Returns the handles and `stop()`. */
export async function startServers(opts = {}, onLine) {
  const env = stackEnv(opts);
  mkdirSync(env.dataDir, { recursive: true });
  if (!opts.skipBuild) build(["orrery-cloud", "orrery-relay"]);
  const bin = join(env.dataDir, "bin");
  // `cloudEnv`: more variables for the server (GitHub, the fake Hetzner…).
  const cloud = start("cloud", privateCopy("orrery-cloud", bin), [], { env: { ...env.cloud, ...(opts.cloudEnv ?? {}) }, onLine });
  const relay = start(
    "relay",
    privateCopy("orrery-relay", bin),
    ["--listen", `127.0.0.1:${env.ports.relay}`, "--cloud", env.cloudUrl, "--relay-token", env.relayToken],
    { env: { RUST_LOG: "orrery_relay=info", NO_COLOR: "1" }, onLine },
  );
  const procs = [cloud, relay];
  const stop = () => {
    for (const p of procs) if (p.exitCode === null && !p.killed) p.kill();
  };
  try {
    await waitHttp(`${env.cloudUrl}/healthz`);
    await waitHttp(`${env.relayUrl}/info`);
  } catch (e) {
    stop();
    throw e;
  }
  return { env, cloud, relay, procs, stop };
}

export { existsSync };
