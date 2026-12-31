// The app's bridge over real git and real files, in a temp folder: no remote, no network. One per test file, which removes
// `home` when it ends.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { AppBridge } from "@getorrery/app";
import { createDouble } from "@getorrery/app/testing";

// The real path: Windows may give the temp folder by its short name, macOS by a link, and git answers with the real one.
export const home = realpathSync.native(mkdtempSync(join(tmpdir(), "orrery-changes-")));
const cfg = join(home, "gitconfig");
writeFileSync(cfg, "");
// Never the machine's own git config (autocrlf, hooks, signing): an empty one, and a fixed name.
const env = { ...process.env, GIT_CONFIG_GLOBAL: cfg, GIT_CONFIG_NOSYSTEM: "1", GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t" };
export const git = (cwd: string, ...args: string[]) => spawnSync("git", args, { cwd, env, encoding: "utf8" });

const bin = join(home, "bin");
mkdirSync(bin);
/** What stands in for the machine: `trash` false has none, `inside` is the only folder git may run in (the node's rule for a session's), `ran` every host command. */
export const host = { trash: true, inside: "", ran: [] as string[] };
/** The texts in the trash, in the order they went. */
export const trashed = () => readdirSync(bin).map((f) => readFileSync(join(bin, f), "utf8"));
export function resetHost() {
  Object.assign(host, { trash: true, inside: "", ran: [] });
  for (const f of readdirSync(bin)) rmSync(join(bin, f));
}

const attempt = <T>(fn: () => T) => {
  try {
    return { ok: true as const, value: fn() };
  } catch (e) {
    return { ok: false as const, error: String(e), ...((e as { code?: string }).code === "ENOENT" ? { code: "missing" } : {}) };
  }
};

export const real: AppBridge = {
  ...createDouble().bridge,
  async exec(cmd, args, opts) {
    if (host.inside && opts?.cwd !== host.inside && !opts?.cwd?.startsWith(`${host.inside}/`)) return { ok: false, refused: { why: `${opts?.cwd} is outside the session's folder`, fix: "run it inside" } };
    const r = spawnSync(cmd, args, { cwd: opts?.cwd, env, encoding: "utf8" });
    return { ok: true, value: { code: r.status ?? 1, stdout: r.stdout ?? "", stderr: r.stderr ?? "", truncated: false } };
  },
  readTextFile: async (path) => attempt(() => readFileSync(path, "utf8")),
  writeTextFile: async (path, text) => attempt(() => (writeFileSync(path, text), null)),
  listDir: async (path) => attempt(() => readdirSync(path, { withFileTypes: true }).map((e) => ({ name: e.name, kind: e.isDirectory() ? ("dir" as const) : ("file" as const), size: 0 }))),
  async run(name, args) {
    const [path] = args as string[];
    host.ran.push(name);
    if (name === "fs.remove") return attempt(() => rmSync(path));
    if (!host.trash) return { ok: false, error: "no trash on this drive" };
    return attempt(() => renameSync(path, join(bin, String(readdirSync(bin).length))));
  },
};
