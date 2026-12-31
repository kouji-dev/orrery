// Delete and Discard against real git, in temp repositories, with a folder that stands in for the system's trash: what a
// person loses is on disk, so the disk is what is checked.
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { installBridge } from "@getorrery/app";
import { deleteFile, discard, loadChanges, loadPatch, mergedChanges, stage, unstage, type FileChange } from "../views/changes";
import { takeSide } from "../views/conflicts";
import { git, home, host, real, resetHost, trashed } from "./real-git";

let n = 0;
const write = (dir: string, file: string, text: string) => {
  mkdirSync(dirname(join(dir, file)), { recursive: true });
  writeFileSync(join(dir, file), text);
};
const read = (dir: string, file: string) => readFileSync(join(dir, file), "utf8");
const status = (dir: string) => git(dir, "status", "--porcelain", "-uall").stdout.split("\n").filter(Boolean);
/** A repository; `files` committed, each with the text "base". */
function repo(...files: string[]): string {
  const dir = join(home, `r${n++}`).replace(/\\/g, "/");
  git(home, "init", "-q", "-b", "main", dir);
  for (const f of files) write(dir, f, "base\n");
  if (files.length) commit(dir);
  return dir;
}
const commit = (dir: string) => {
  git(dir, "add", ".");
  git(dir, "commit", "-q", "-m", "c");
};
/** The dialog's row for `path`, and an agent's (the unstaged list). */
async function row(dir: string, path: string, from: "dialog" | "agent" = "dialog"): Promise<FileChange> {
  const s = await loadChanges(dir);
  if (!s.ok) throw new Error(s.why);
  const c = (from === "agent" ? s.changes.unstaged : mergedChanges(s.changes.staged, s.changes.unstaged)).find((x) => x.path === path);
  if (!c) throw new Error(`${path} is not listed`);
  return c;
}
const HEAD = { head: true };
/** Windows makes links only with the right to: false there. */
const links = (() => {
  try {
    symlinkSync(home, join(home, "link"), "dir");
    return true;
  } catch {
    return false;
  }
})();

beforeAll(() => installBridge(real));
beforeEach(resetHost);
afterAll(() => {
  installBridge(undefined);
  rmSync(home, { recursive: true, force: true });
});

describe("a name is a name, never a pattern", () => {
  it("leaves I.tsx alone when [Id].tsx is discarded, by the dialog and by an agent", async () => {
    for (const from of ["dialog", "agent"] as const) {
      resetHost();
      const dir = repo("[Id].tsx", "I.tsx", "d.tsx");
      for (const f of ["[Id].tsx", "I.tsx", "d.tsx"]) write(dir, f, "work\n");
      expect(await discard(dir, await row(dir, "[Id].tsx", from), { head: from === "dialog" })).toEqual({ ok: true });
      expect(["[Id].tsx", "I.tsx", "d.tsx"].map((f) => read(dir, f))).toEqual(["base\n", "work\n", "work\n"]);
      expect(trashed()).toEqual(["work\n"]);
    }
  });

  it("leaves i.tsx alone when the untracked [id].tsx is discarded", async () => {
    const dir = repo("a.ts");
    write(dir, "[id].tsx", "one\n");
    write(dir, "i.tsx", "two\n");
    expect(await discard(dir, await row(dir, "[id].tsx"), HEAD)).toEqual({ ok: true });
    expect(status(dir)).toEqual(["?? i.tsx"]);
    expect(trashed()).toEqual(["one\n"]);
  });

  it("stages, unstages, diffs and takes a side of [Id].tsx only", async () => {
    const dir = repo("[Id].tsx", "I.tsx");
    const both = (text: string) => ["[Id].tsx", "I.tsx"].forEach((f) => write(dir, f, text));
    both("ours\n");
    expect(await stage(dir, "[Id].tsx")).toEqual({ ok: true });
    expect(status(dir)).toEqual([" M I.tsx", "M  [Id].tsx"]);
    git(dir, "add", ".");
    expect(await unstage(dir, "[Id].tsx")).toEqual({ ok: true });
    expect(status(dir)).toEqual(["M  I.tsx", " M [Id].tsx"]);
    git(dir, "reset", "-q");
    const p = await loadPatch(dir, await row(dir, "[Id].tsx"), false);
    expect(p.ok && p.patch.hunks.length).toBe(1);

    commit(dir);
    git(dir, "switch", "-q", "-c", "feat", "HEAD~1");
    both("theirs\n");
    commit(dir);
    git(dir, "switch", "-q", "main");
    git(dir, "merge", "feat");
    expect(await takeSide(dir, await row(dir, "[Id].tsx"), "theirs")).toEqual({ ok: true });
    expect(read(dir, "[Id].tsx")).toBe("theirs\n");
    expect(read(dir, "I.tsx")).toContain("<<<<<<<");
  });

  it("discards and stages a file named -x.ts", async () => {
    const dir = repo("-x.ts");
    write(dir, "-x.ts", "work\n");
    expect(await discard(dir, await row(dir, "-x.ts"), HEAD)).toEqual({ ok: true });
    expect(read(dir, "-x.ts")).toBe("base\n");
    write(dir, "-x.ts", "work\n");
    expect(await stage(dir, "-x.ts")).toEqual({ ok: true });
    expect(status(dir)).toEqual(["M  -x.ts"]);
  });

  // Windows cannot hold the name.
  it.skipIf(process.platform === "win32")("a file named :!z.ts is one file", async () => {
    const dir = repo(":!z.ts", "a.ts");
    for (const f of [":!z.ts", "a.ts"]) write(dir, f, "work\n");
    expect(await discard(dir, await row(dir, ":!z.ts"), HEAD)).toEqual({ ok: true });
    expect([read(dir, ":!z.ts"), read(dir, "a.ts")]).toEqual(["base\n", "work\n"]);
  });
});

describe("what a discard puts back, and what it keeps", () => {
  it("the file as it was is in the trash, and the committed version is back", async () => {
    const dir = repo("a.ts");
    write(dir, "a.ts", "staged\n");
    git(dir, "add", ".");
    write(dir, "a.ts", "work\n");
    expect(await discard(dir, await row(dir, "a.ts"), HEAD)).toEqual({ ok: true });
    expect(read(dir, "a.ts")).toBe("base\n");
    expect(status(dir)).toEqual([]);
    expect(trashed()).toEqual(["work\n"]);
  });

  it("refuses a repository inside the project, a submodule and a folder in a file's place, for Delete and Discard, and nothing moves", async () => {
    const dir = repo("a.ts");
    const refused = async (path: string) => {
      const c = await row(dir, path);
      const why = `${path} is a folder on disk.`;
      expect(await discard(dir, c, HEAD)).toMatchObject({ ok: false, why });
      expect(await deleteFile(dir, c)).toMatchObject({ ok: false, why });
    };
    git(home, "init", "-q", "-b", "main", `${dir}/n`);
    write(dir, "n/w", "base\n");
    commit(`${dir}/n`);
    await refused("n/");
    commit(dir); // git holds `n` as a submodule: no slash any more
    write(dir, "n/w", "work\n");
    expect(status(dir)).toEqual([" M n"]);
    await refused("n");
    rmSync(join(dir, "a.ts"));
    write(dir, "a.ts/x", "work\n");
    await refused("a.ts");
    expect([read(dir, "n/w"), read(dir, "a.ts/x")]).toEqual(["work\n", "work\n"]);
    expect(host.ran).toEqual([]);
  });

  /** `d/a.ts` and a file renamed from `d`, with something else at `d` now: refused whoever asks, naming `d`. */
  const refusesFor = async (dir: string) => {
    const inWay = (name: string) => ({ ok: false, why: `d is in the way of ${name}: it is a file or a link, not a folder.` });
    expect(await discard(dir, await row(dir, "d/a.ts"), HEAD)).toMatchObject(inWay("d/a.ts"));
    expect(await discard(dir, await row(dir, "d/a.ts", "agent"))).toMatchObject(inWay("d/a.ts"));
    expect(await discard(dir, { path: "new.ts", from: "d/old.ts", kind: "renamed" }, HEAD)).toMatchObject(inWay("d/old.ts"));
    expect(host.ran).toEqual([]);
  };

  it("refuses a file whose folder became a file, and that file keeps its text", async () => {
    const dir = repo("d/a.ts", "new.ts");
    rmSync(join(dir, "d"), { recursive: true });
    write(dir, "d", "mine\n");
    await refusesFor(dir);
    expect(read(dir, "d")).toBe("mine\n");
  });

  it.skipIf(!links)("refuses a file whose folder became a link, and nothing beyond the link moves", async () => {
    const dir = repo("d/a.ts", "e/a.ts", "new.ts");
    rmSync(join(dir, "d"), { recursive: true });
    symlinkSync(join(dir, "e"), join(dir, "d"), "dir");
    await refusesFor(dir);
    expect(read(dir, "e/a.ts")).toBe("base\n");
  });

  it("a rename goes back to its old name, the new file in the trash", async () => {
    const dir = repo("old.ts");
    git(dir, "mv", "old.ts", "new.ts");
    expect(await discard(dir, await row(dir, "new.ts"), HEAD)).toEqual({ ok: true });
    expect(status(dir)).toEqual([]);
    expect([read(dir, "old.ts"), existsSync(join(dir, "new.ts"))]).toEqual(["base\n", false]);
    expect(trashed()).toEqual(["base\n"]);
  });

  it("refuses a rename whose old name is taken, and the other file keeps its text", async () => {
    const dir = repo("old.ts");
    git(dir, "mv", "old.ts", "new.ts");
    write(dir, "old.ts", "mine\n");
    expect(await discard(dir, await row(dir, "new.ts"), HEAD)).toMatchObject({ ok: false, why: "old.ts, the old name of new.ts, is taken." });
    expect([read(dir, "old.ts"), read(dir, "new.ts")]).toEqual(["mine\n", "base\n"]);
    expect(host.ran).toEqual([]);
  });

  it("refuses an agent's discard of a rename that is only noted", async () => {
    const dir = repo("old.ts");
    renameSync(join(dir, "old.ts"), join(dir, "new.ts"));
    git(dir, "add", "-N", "new.ts");
    expect(await discard(dir, await row(dir, "new.ts", "agent"))).toMatchObject({ ok: false, why: "new.ts is a rename of old.ts that is only noted (git add -N)." });
    expect(host.ran).toEqual([]);
  });

  it("never touches the file a copy was made from", async () => {
    const dir = repo();
    git(dir, "config", "status.renames", "copies");
    write(dir, "a.ts", "1\n2\n3\n4\n5\n");
    commit(dir);
    write(dir, "b.ts", "1\n2\n3\n4\n5\n");
    write(dir, "a.ts", "1\n2\n3\n4\n5\n6\n");
    git(dir, "add", ".");
    const c = await row(dir, "b.ts");
    expect(c).toMatchObject({ kind: "copied", from: "a.ts" });
    expect(await discard(dir, c, HEAD)).toEqual({ ok: true });
    expect(status(dir)).toEqual(["M  a.ts"]);
    expect(trashed()).toEqual(["1\n2\n3\n4\n5\n"]);
  });

  it("a file untracked with git rm --cached goes to the trash before git writes over it", async () => {
    const dir = repo("a.ts");
    git(dir, "rm", "-q", "--cached", "a.ts");
    write(dir, "a.ts", "work\n");
    const c = await row(dir, "a.ts");
    expect(c.kind).toBe("deleted");
    expect(await discard(dir, c, HEAD)).toEqual({ ok: true });
    expect(read(dir, "a.ts")).toBe("base\n");
    expect(trashed()).toEqual(["work\n"]);
  });

  it("a new file is discarded before the first commit, and one noted with add -N keeps its text in the trash", async () => {
    const unborn = repo();
    write(unborn, "n.ts", "staged\n");
    git(unborn, "add", ".");
    write(unborn, "n.ts", "work\n");
    expect(await discard(unborn, await row(unborn, "n.ts"), HEAD)).toEqual({ ok: true });
    expect(status(unborn)).toEqual([]);

    const dir = repo("a.ts");
    write(dir, "n.ts", "noted\n");
    git(dir, "add", "-N", "n.ts");
    expect(await discard(dir, await row(dir, "n.ts", "agent"))).toEqual({ ok: true });
    expect(status(dir)).toEqual([]);
    expect(trashed()).toEqual(["work\n", "noted\n"]);
  });

  it("a new file staged, then deleted, leaves the list before the first commit too", async () => {
    for (const dir of [repo(), repo("a.ts")]) {
      write(dir, "n.ts", "new\n");
      git(dir, "add", ".");
      rmSync(join(dir, "n.ts"));
      expect(await discard(dir, await row(dir, "n.ts"), HEAD)).toEqual({ ok: true });
      expect(status(dir)).toEqual([]);
    }
  });

  it("with no trash nothing changes and the question comes again; for good, git alone puts it back", async () => {
    const dir = repo("a.ts");
    write(dir, "a.ts", "work\n");
    write(dir, "n.ts", "new\n");
    host.trash = false;
    const [a, fresh] = [await row(dir, "a.ts"), await row(dir, "n.ts")];
    for (const c of [a, fresh]) expect(await discard(dir, c, HEAD)).toMatchObject({ ok: false, retry: true, why: "no trash on this drive" });
    expect(await deleteFile(dir, a)).toMatchObject({ ok: false, retry: true });
    expect(status(dir)).toEqual([" M a.ts", "?? n.ts"]);
    host.ran = [];
    expect(await discard(dir, a, { head: true, forGood: true })).toEqual({ ok: true });
    expect(read(dir, "a.ts")).toBe("base\n");
    expect(host.ran).toEqual([]);
    expect(await discard(dir, fresh, { head: true, forGood: true })).toEqual({ ok: true });
    expect(status(dir)).toEqual([]);
  });

  it("git that fails after the move says the file is in the trash, and a second discard ends it", async () => {
    const dir = repo("a.ts");
    write(dir, "a.ts", "work\n");
    write(dir, ".git/index.lock", "");
    expect(await discard(dir, await row(dir, "a.ts"), HEAD)).toMatchObject({ ok: false, why: expect.stringMatching(/^a\.ts is in the Recycle Bin or Trash, but git could not finish: /) });
    expect(trashed()).toEqual(["work\n"]);
    rmSync(join(dir, ".git/index.lock"));
    expect(await discard(dir, await row(dir, "a.ts"), HEAD)).toEqual({ ok: true });
    expect(read(dir, "a.ts")).toBe("base\n");
    expect(trashed()).toHaveLength(1);
  });

  it("a session in a subfolder discards its own file and refuses one above it", async () => {
    const dir = repo("web/a.ts", "web/web/a.ts", "top.ts");
    for (const f of ["web/a.ts", "web/web/a.ts", "top.ts"]) write(dir, f, "work\n");
    const web = `${dir}/web`;
    host.inside = web;
    expect(await discard(web, await row(web, "web/a.ts"), HEAD)).toEqual({ ok: true });
    expect([read(dir, "web/a.ts"), read(dir, "web/web/a.ts")]).toEqual(["base\n", "work\n"]);
    // On Linux `Web/` is another folder than `web/`: the case counts.
    for (const path of ["top.ts", "Web/a.ts"])
      expect(await discard(web, { path, kind: "modified" }, HEAD)).toMatchObject({ ok: false, why: `${path} is outside the session's folder.` });
    expect(read(dir, "top.ts")).toBe("work\n");
  });
});
