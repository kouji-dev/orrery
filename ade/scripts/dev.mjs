// `pnpm dev`: the ADE in dev, isolated from the installed Orrery.
//   - harness built from this checkout, ORRERY_HARNESS_BIN -> its orrery.exe
//   - ORRERY_HARNESS_HOME -> <repo>/.dev/orrery-home (node, config, sessions)
//   - app identifier com.kouji.orrery.dev (own app data), via tauri.dev.conf.json
import { spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ADE = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = resolve(ADE, "..");
const EXE = process.platform === "win32" ? ".exe" : "";

/** The shared cargo target of this repo (CLAUDE.md rule), else the checkout's own. */
export function targetDir(env = process.env) {
  if (env.CARGO_TARGET_DIR) return env.CARGO_TARGET_DIR;
  const r = spawnSync(process.execPath, [join(homedir(), ".claude/scripts/cargo-shared-target.mjs")], { cwd: REPO, encoding: "utf8" });
  const line = r.status === 0 ? r.stdout.trim().split(/\r?\n/).pop() : "";
  return line || join(REPO, "target");
}

export function devEnv(target, env = process.env) {
  return {
    ...env,
    CARGO_TARGET_DIR: target,
    ORRERY_HARNESS_BIN: join(target, "debug", `orrery${EXE}`),
    ORRERY_HARNESS_HOME: env.ORRERY_HARNESS_HOME || join(REPO, ".dev", "orrery-home"),
  };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const env = devEnv(targetDir());
  mkdirSync(env.ORRERY_HARNESS_HOME, { recursive: true });
  const run = (cmd, args, cwd) => {
    const r = spawnSync(cmd, args, { cwd, env, stdio: "inherit", shell: process.platform === "win32" });
    if (r.status !== 0) process.exit(r.status ?? 1);
  };
  // Builds orrery and stages the shipped extensions (providers included) beside it, as a release
  // does (plan 39 P9); --no-install leaves the user's ~/.orrery alone.
  run("cargo", ["xtask", "dev-extensions", "--shipped", "--no-install"], REPO);
  run("pnpm", ["exec", "tauri", "dev", "--config", "src-tauri/tauri.dev.conf.json", ...process.argv.slice(2)], ADE);
}
