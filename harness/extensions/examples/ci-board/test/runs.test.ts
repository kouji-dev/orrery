import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import { age, GH_ARGS, loadRuns, parseRuns } from "../views/runs";

const KEY = `exec gh ${GH_ARGS.join(" ")}`;
const JSON_RUNS = JSON.stringify([
  { status: "completed", conclusion: "success", name: "test", headBranch: "main", createdAt: "2026-11-22T10:00:00Z" },
  { status: "completed", conclusion: "failure", name: "lint", headBranch: "fix/x", createdAt: "2026-11-22T09:00:00Z" },
  { status: "in_progress", conclusion: "", name: "release", headBranch: "main", createdAt: "2026-11-22T10:05:00Z" },
  { status: "queued", conclusion: "", name: "docs", headBranch: "main", createdAt: "2026-11-22T10:06:00Z" },
]);

describe("parseRuns", () => {
  it("turns each run into a state word and a glyph", () => {
    const b = parseRuns(JSON_RUNS);
    expect(b.ok && b.runs.map((r) => `${r.glyph} ${r.state} ${r.name} ${r.branch}`)).toEqual([
      "✓ success test main",
      "✗ failure lint fix/x",
      "● running release main",
      "○ queued docs main",
    ]);
  });

  it("reads an empty list as no runs", () => {
    expect(parseRuns("[]")).toEqual({ ok: true, runs: [] });
  });

  it("refuses output that is not a list of runs, with a fix", () => {
    expect(parseRuns("nope")).toMatchObject({ ok: false, why: expect.stringContaining("not JSON") });
    expect(parseRuns("{}")).toMatchObject({ ok: false, why: expect.stringContaining("not a list") });
  });
});

describe("age", () => {
  const now = Date.parse("2026-11-22T10:10:00Z");
  it("says seconds, minutes, hours and days", () => {
    expect(age("2026-11-22T10:09:30Z", now)).toBe("30s");
    expect(age("2026-11-22T10:00:00Z", now)).toBe("10m");
    expect(age("2026-11-22T07:10:00Z", now)).toBe("3h");
    expect(age("2026-11-19T10:10:00Z", now)).toBe("3d");
    expect(age("", now)).toBe("");
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("runs gh in the agent's folder", async () => {
    app = createDouble({ answers: { [KEY]: execOk(JSON_RUNS) } }).install();
    const b = await loadRuns("/p/shop");
    expect(b.ok && b.runs).toHaveLength(4);
    expect(app.calls[0]).toEqual({ fn: "exec", args: ["gh", GH_ARGS, { cwd: "/p/shop" }] });
  });

  it("shows the node's refusal when [requires] spawn does not list gh", async () => {
    app = createDouble({
      answers: { [KEY]: refuse("`ci-board` may not run `gh`", 'add "gh" to [requires] spawn in its orrery.toml') },
    }).install();
    expect(await loadRuns("/p")).toEqual({
      ok: false,
      why: "`ci-board` may not run `gh`",
      fix: 'add "gh" to [requires] spawn in its orrery.toml',
    });
  });

  it("says gh is missing and how to install it", async () => {
    app = createDouble({ answers: { [KEY]: fail("`gh` was not found on this machine's PATH") } }).install();
    expect(await loadRuns("/p")).toMatchObject({ ok: false, fix: expect.stringContaining("https://cli.github.com") });
  });

  it("says gh is signed out", async () => {
    app = createDouble({ answers: { [KEY]: execOk("", 4, "To get started with GitHub CLI, please run:  gh auth login") } }).install();
    expect(await loadRuns("/p")).toMatchObject({ ok: false, why: "gh is not signed in to GitHub." });
  });
});
