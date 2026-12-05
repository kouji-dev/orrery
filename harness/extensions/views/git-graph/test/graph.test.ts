import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, refuse, type Double } from "@getorrery/app/testing";
import { BRANCH_ARGS, branchText, filesArgs, loadFiles, loadGraph, LOG_ARGS, parseBranches, parseFiles, parseLog, parseRefs, rowText } from "../views/graph";

const US = "\x1f";
const BRANCHES = [`*${US}main${US}origin/main${US}[ahead 1]`, ` ${US}fix/x${US}${US}`, ` ${US}old${US}origin/old${US}[gone]`, ""].join("\n");
const LOG = [
  `*   ${US}a1b2c3d${US}HEAD -> main, origin/main${US}Merge fix/x${US}Ann${US}2 hours ago`,
  "|\\  ",
  `| * ${US}e4f5a6b${US}fix/x${US}Fix the thing${US}Bo${US}3 hours ago`,
  "|/  ",
  `* ${US}c7d8e9f${US}${US}First${US}Ann${US}2 days ago`,
  "",
].join("\n");

describe("parse", () => {
  it("reads branches, the current one, upstreams and tracking", () => {
    expect(parseBranches(BRANCHES).map(branchText)).toEqual(["* main → origin/main (ahead 1)", "  fix/x", "  old → origin/old (gone)"]);
  });

  it("reads commits and the graph rows between them", () => {
    const rows = parseLog(LOG);
    expect(rows.map(rowText)).toEqual([
      "*   a1b2c3d (HEAD -> main, origin/main) Merge fix/x",
      "|\\",
      "| * e4f5a6b (fix/x) Fix the thing",
      "|/",
      "* c7d8e9f First",
    ]);
    expect(rows[2].commit).toEqual({ hash: "e4f5a6b", refs: "fix/x", subject: "Fix the thing", author: "Bo", age: "3 hours ago" });
  });

  it("reads nothing from empty output", () => {
    expect(parseLog("")).toEqual([]);
    expect(parseBranches("")).toEqual([]);
  });
});

describe("refs and a commit's files", () => {
  it("sorts the refs by kind, knowing a local branch with a slash from a remote one", () => {
    expect(parseRefs("HEAD -> main, origin/main, fix/x, tag: v1.0", new Set(["main", "fix/x"]))).toEqual([
      { name: "main", kind: "head" },
      { name: "origin/main", kind: "remote" },
      { name: "fix/x", kind: "local" },
      { name: "v1.0", kind: "tag" },
    ]);
    expect(parseRefs("", new Set())).toEqual([]);
  });

  it("reads a commit's files, a rename by its new path", () => {
    expect(parseFiles("M\tsrc/a.ts\r\nA\tnew.ts\nR100\told.ts\tmoved.ts\n\n")).toEqual([
      { status: "M", path: "src/a.ts" },
      { status: "A", path: "new.ts" },
      { status: "R", path: "moved.ts" },
    ]);
  });
});

describe("with the double", () => {
  it("reads a commit's files in the agent's folder", async () => {
    const app = createDouble({ answers: { [`exec git ${filesArgs("a1b2c3d").join(" ")}`]: execOk("D\tgone.ts\n") } }).install();
    expect(await loadFiles("/p", "a1b2c3d")).toEqual({ ok: true, files: [{ status: "D", path: "gone.ts" }] });
    expect(app.calls[0].args[2]).toEqual({ cwd: "/p" });
    app.uninstall();
  });

  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const B = `exec git ${BRANCH_ARGS.join(" ")}`;
  const L = `exec git ${LOG_ARGS.join(" ")}`;

  it("runs both reads in the agent's folder", async () => {
    app = createDouble({ answers: { [B]: execOk(BRANCHES), [L]: execOk(LOG) } }).install();
    const g = await loadGraph("/p/shop");
    expect(g.ok && [g.branches.length, g.rows.length]).toEqual([3, 5]);
    expect(app.calls.map((c) => c.args[2])).toEqual([{ cwd: "/p/shop" }, { cwd: "/p/shop" }]);
  });

  it("says a folder is not a repository, and a repository without commits", async () => {
    app = createDouble({ answers: { [B]: execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") } }).install();
    expect(await loadGraph("/tmp")).toMatchObject({ ok: false, why: "This folder is not a git repository." });
    app.answers[B] = execOk("");
    app.answers[L] = execOk("", 128, "fatal: your current branch 'main' does not have any commits yet");
    expect(await loadGraph("/p")).toEqual({ ok: false, why: "No commits yet.", fix: "Make a first commit, then press r." });
  });

  it("shows the node's refusal as it is", async () => {
    app = createDouble({ answers: { [B]: refuse("`git-graph` may not run `git`", 'add "git" to [requires] spawn') } }).install();
    expect(await loadGraph("/p")).toMatchObject({ ok: false, why: "`git-graph` may not run `git`" });
  });
});
