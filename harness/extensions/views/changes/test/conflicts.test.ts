import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";
import { installBridge, type AppBridge } from "@getorrery/app";
import { createDouble, execOk, type Double } from "@getorrery/app/testing";
import { deleteBranch, parseBranches, parseStatus, renameBranch, toggleUpstream, upstreamText, type Branch } from "../views/changes";
import {
  continueOp,
  continueProblem,
  defaultBase,
  loadOperation,
  markersLeft,
  markResolved,
  mergeFrom,
  operationText,
  parseConflicts,
  resolvePrompt,
  takeHunk,
  takeSide,
  updateFrom,
  updateProblem,
  writeConflict,
} from "../views/conflicts";

const TWO = "a\n<<<<<<< HEAD\nours 1\n=======\ntheirs 1\n>>>>>>> main\nb\n<<<<<<< HEAD\nours 2\n=======\ntheirs 2\n>>>>>>> main\nc\n";

describe("parseConflicts", () => {
  it("splits text and hunks, with each side and its label", () => {
    const p = parseConflicts(TWO);
    if (!p.ok) throw new Error(p.why);
    expect(p.hunks).toHaveLength(2);
    expect(p.hunks[0]).toMatchObject({ ours: "ours 1\n", theirs: "theirs 1\n", oursLabel: "HEAD", theirsLabel: "main", line: 2 });
    expect(p.hunks[0].base).toBeUndefined();
    expect(p.pieces.filter((x) => typeof x === "string")).toEqual(["a\n", "b\n", "c\n"]);
  });

  it("reads diff3's base", () => {
    const p = parseConflicts("<<<<<<< HEAD\nx = 2\n||||||| merged common ancestors\nx = 1\n=======\nx = 3\n>>>>>>> feat\n");
    expect(p.ok && p.hunks[0]).toMatchObject({ ours: "x = 2\n", base: "x = 1\n", theirs: "x = 3\n" });
  });

  it("refuses nested or unended markers, never guesses", () => {
    const nested = parseConflicts("<<<<<<< HEAD\na\n<<<<<<< inner\nb\n=======\nc\n>>>>>>> x\n=======\nd\n>>>>>>> main\n");
    expect(nested).toMatchObject({ ok: false, why: expect.stringMatching(/line 3 are nested/) });
    expect(parseConflicts("<<<<<<< HEAD\na\n=======\nb\n")).toMatchObject({ ok: false, why: expect.stringMatching(/no end marker/) });
    expect(parseConflicts("<<<<<<< HEAD\na\n>>>>>>> main\n")).toMatchObject({ ok: false });
  });

  it("leaves a lone ======= or a longer run of < as text", () => {
    const p = parseConflicts("Title\n=======\n<<<<<<<< not a marker\n");
    expect(p.ok && p.hunks.length).toBe(0);
    expect(markersLeft("Title\n=======\n")).toBe(0);
  });
});

describe("takeHunk", () => {
  const p = parseConflicts(TWO);
  if (!p.ok) throw new Error(p.why);
  it("rewrites only the hunk asked for, the other's markers kept", () => {
    expect(takeHunk(p, 0, "ours")).toBe("a\nours 1\nb\n<<<<<<< HEAD\nours 2\n=======\ntheirs 2\n>>>>>>> main\nc\n");
    expect(takeHunk(p, 1, "theirs")).toBe("a\n<<<<<<< HEAD\nours 1\n=======\ntheirs 1\n>>>>>>> main\nb\ntheirs 2\nc\n");
    expect(takeHunk(p, 0, "both")).toMatch(/^a\nours 1\ntheirs 1\nb\n/);
    expect(markersLeft(takeHunk(p, 0, "ours"))).toBe(1);
  });

  it("keeps CRLF line ends", () => {
    const crlf = TWO.replace(/\n/g, "\r\n");
    const q = parseConflicts(crlf);
    if (!q.ok) throw new Error(q.why);
    const out = takeHunk(q, 0, "both");
    expect(out.startsWith("a\r\nours 1\r\ntheirs 1\r\nb\r\n")).toBe(true);
    expect(out.replace(/\r\n/g, "")).not.toMatch(/\n/);
    expect(markersLeft(crlf)).toBe(2);
  });
});

describe("words", () => {
  it("names the operation, the merged branch and the conflict kinds", () => {
    expect(operationText({ kind: "merge", into: "feat/x", from: "main" })).toBe("Merging main into feat/x");
    expect(operationText({ kind: "rebase", into: "feat/x", from: "", step: 2, total: 5 })).toBe("Rebasing feat/x · 2 of 5");
    expect(mergeFrom("Merge remote-tracking branch 'origin/main' into feat/x", "abc")).toBe("origin/main");
    expect(mergeFrom("", "0123456789")).toBe("0123456");
    expect(parseStatus("DU gone.ts\0AA both.ts\0").unstaged.map((c) => c.conflict)).toEqual(["deleted-by-us", "added-by-both"]);
    expect(continueProblem(2)?.why).toBe("2 files are still in conflict.");
    expect(continueProblem(0)).toBeUndefined();
  });

  it("asks the agent with the files and the way out, never to abort or push", () => {
    const t = resolvePrompt({ kind: "rebase", into: "feat/x", from: "" }, ["a.ts", "b.ts"]);
    expect(t).toMatch(/^Rebasing feat\/x stopped on conflicts in 2 files: a\.ts, b\.ts\./);
    expect(t).toMatch(/git rebase --continue/);
    expect(t).toMatch(/Do not abort and do not push\./);
  });

  it("refuses an update from the default branch with what to do", () => {
    const base = { name: "main", ref: "origin/main", remote: "origin" };
    const at = { branch: "feat", dirty: false, pending: "" };
    expect(updateProblem("merge", base, at)).toBeUndefined();
    expect(updateProblem("merge", base, { ...at, dirty: true })).toBeUndefined();
    expect(updateProblem("rebase", base, { ...at, dirty: true })?.fix).toMatch(/Commit or stash/);
    expect(updateProblem("merge", base, { ...at, branch: "main" })?.why).toBe("This is main itself.");
    expect(updateProblem("rebase", base, { ...at, detached: true })?.why).toMatch(/not on a branch/);
    expect(updateProblem("merge", base, { ...at, pending: "merge" })?.why).toMatch(/in progress/);
  });
});

describe("branch actions", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const root = { "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/r\n") };

  it("reads each local branch's upstream and its namesake on the remote", () => {
    const out = "refs/heads/main\0*\0origin/main\nrefs/heads/feat\0 \0\nrefs/remotes/origin/main\0 \0\nrefs/remotes/origin/feat\0 \0\n";
    expect(parseBranches(out)).toEqual([
      { name: "main", current: true, upstream: "origin/main", onRemote: "origin" },
      { name: "feat", current: false, onRemote: "origin" },
    ]);
  });

  it("toggles the upstream: unset, track the namesake, or publish", async () => {
    app = createDouble({
      answers: {
        ...root,
        "exec git --no-optional-locks remote": execOk("origin\n"),
        "exec git branch --unset-upstream main": execOk(""),
        "exec git branch --set-upstream-to=origin/feat feat": execOk(""),
        "exec git push --set-upstream origin new": execOk(""),
      },
    }).install();
    const b = (x: Partial<Branch>): Branch => ({ name: "x", current: false, ...x });
    expect(await toggleUpstream("/r", b({ name: "main", upstream: "origin/main" }))).toEqual({ ok: true });
    expect(await toggleUpstream("/r", b({ name: "feat", onRemote: "origin" }))).toEqual({ ok: true });
    expect(await toggleUpstream("/r", b({ name: "new" }))).toEqual({ ok: true });
    expect([upstreamText(b({ upstream: "origin/x" })), upstreamText(b({ onRemote: "origin" })), upstreamText(b({}))]).toEqual(["Stop tracking origin/x", "Track origin/x", "Publish"]);
  });

  it("renames, and refuses to delete the branch checked out", async () => {
    app = createDouble({ answers: { ...root, "exec git branch -m old new": execOk("") } }).install();
    expect(await renameBranch("/r", "old", " new ")).toEqual({ ok: true });
    expect(await deleteBranch("/r", { name: "main", current: true })).toMatchObject({ ok: false, why: "main is checked out here." });
    expect(app.calls.some((c) => c.fn === "exec" && (c.args[1] as string[]).includes("-d"))).toBe(false);
  });

  it("takes a whole side; a side that deleted the file removes it", async () => {
    app = createDouble({ answers: { ...root, "exec git checkout --theirs -- a.ts": execOk(""), "exec git rm -q -- gone.ts": execOk("") } }).install();
    expect(await takeSide("/r", { path: "a.ts", kind: "conflict", conflict: "both-modified" }, "theirs")).toEqual({ ok: true });
    expect(await takeSide("/r", { path: "gone.ts", kind: "conflict", conflict: "deleted-by-us" }, "ours")).toEqual({ ok: true });
  });
});

// ── Against real git, in temp repositories: no remote, no network ───────────────────────────────────────────────

const home = mkdtempSync(join(tmpdir(), "orrery-conflicts-"));
const cfg = join(home, "gitconfig");
writeFileSync(cfg, "");
// Never the machine's own git config (autocrlf, hooks, signing): an empty one, and a fixed name.
const env = { ...process.env, GIT_CONFIG_GLOBAL: cfg, GIT_CONFIG_NOSYSTEM: "1", GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t" };
const git = (cwd: string, ...args: string[]) => spawnSync("git", args, { cwd, env, encoding: "utf8" });

const real: AppBridge = {
  ...createDouble().bridge,
  async exec(cmd, args, opts) {
    const r = spawnSync(cmd, args, { cwd: opts?.cwd, env, encoding: "utf8" });
    return { ok: true, value: { code: r.status ?? 1, stdout: r.stdout ?? "", stderr: r.stderr ?? "", truncated: false } };
  },
  async readTextFile(path) {
    try {
      return { ok: true, value: readFileSync(path, "utf8") };
    } catch (e) {
      return { ok: false, error: String(e) };
    }
  },
  async writeTextFile(path, text) {
    writeFileSync(path, text);
    return { ok: true, value: null };
  },
};

let n = 0;
/** main: a.txt "1"; feat: "2" (and, with `steps`, more commits); main again: "3". On feat, nothing run yet. */
function repo(steps = 1): string {
  const dir = join(home, `r${n++}`);
  git(home, "init", "-q", "-b", "main", dir);
  writeFileSync(join(dir, "a.txt"), "top\nx = 1\nend\n");
  git(dir, "add", "a.txt");
  git(dir, "commit", "-q", "-m", "one");
  git(dir, "switch", "-q", "-c", "feat");
  for (let i = 0; i < steps; i++) {
    writeFileSync(join(dir, "a.txt"), `top\nx = ${2 + i * 10}\nend\n`);
    git(dir, "commit", "-q", "-am", `feat ${i}`);
  }
  git(dir, "switch", "-q", "main");
  writeFileSync(join(dir, "a.txt"), "top\nx = 3\nend\n");
  git(dir, "commit", "-q", "-am", "three");
  git(dir, "switch", "-q", "feat");
  return dir.replace(/\\/g, "/");
}

describe("against real git", () => {
  beforeAll(() => installBridge(real));
  afterAll(() => {
    installBridge(undefined);
    rmSync(home, { recursive: true, force: true });
  });

  it("merges the default branch, stops on the conflict, and is read from MERGE_HEAD", async () => {
    const dir = repo();
    const base = await defaultBase(dir);
    expect(base).toEqual({ name: "main", ref: "main", remote: "" });
    expect(await updateFrom(dir, "merge", base!)).toEqual({ ok: true, conflicted: true });
    expect(await loadOperation(dir, "feat")).toEqual({ kind: "merge", into: "feat", from: "main" });
    const text = readFileSync(join(dir, "a.txt"), "utf8");
    const p = parseConflicts(text);
    expect(p.ok && p.hunks[0]).toMatchObject({ ours: "x = 2\n", base: "x = 1\n", theirs: "x = 3\n" });

    const c = { path: "a.txt", kind: "conflict" as const, conflict: "both-modified" as const };
    expect(await markResolved(dir, c)).toMatchObject({ ok: false, why: "a.txt still has 1 conflict." });
    expect(await writeConflict(dir, "a.txt", takeHunk(p as Extract<typeof p, { ok: true }>, 0, "both"))).toEqual({ ok: true });
    expect(readFileSync(join(dir, "a.txt"), "utf8")).toBe("top\nx = 2\nx = 3\nend\n");
    expect(await markResolved(dir, c)).toEqual({ ok: true });
    expect(await continueOp(dir, "merge")).toEqual({ ok: true });
    expect(await loadOperation(dir, "feat")).toBeUndefined();
    expect(git(dir, "log", "-1", "--format=%s").stdout.trim()).toBe("Merge branch 'main' into feat");
  });

  it("rebases onto the default branch and says which step it stopped on", async () => {
    const dir = repo(3);
    const r = await updateFrom(dir, "rebase", { name: "main", ref: "main", remote: "" });
    expect(r).toEqual({ ok: true, conflicted: true });
    expect(await loadOperation(dir, "abc1234")).toEqual({ kind: "rebase", into: "feat", from: "", step: 1, total: 3 });
  });

  it("finds a cherry-pick from CHERRY_PICK_HEAD", async () => {
    const dir = repo();
    const sha = git(dir, "rev-parse", "main").stdout.trim();
    git(dir, "cherry-pick", "main");
    expect(await loadOperation(dir, "feat")).toEqual({ kind: "cherry-pick", into: "feat", from: sha.slice(0, 7) });
  });

  it("says when a branch to delete is not merged, then deletes it on the second yes", async () => {
    const dir = repo();
    git(dir, "switch", "-q", "main");
    const feat = { name: "feat", current: false };
    expect(await deleteBranch(dir, feat)).toMatchObject({ ok: false, unmerged: true, why: "feat has commits no other branch has." });
    expect(await deleteBranch(dir, feat, true)).toEqual({ ok: true });
    expect(git(dir, "branch", "--list", "feat").stdout.trim()).toBe("");
  });
});
