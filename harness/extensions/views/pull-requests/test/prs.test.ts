import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import { checksText, LIST_ARGS, loadDetail, loadList, parseDetail, parseList, viewArgs } from "../views/prs";

const ROLLUP = [
  { __typename: "CheckRun", name: "test", status: "COMPLETED", conclusion: "SUCCESS" },
  { __typename: "CheckRun", name: "lint", status: "COMPLETED", conclusion: "FAILURE" },
  { __typename: "CheckRun", name: "e2e", status: "IN_PROGRESS", conclusion: "" },
  { __typename: "StatusContext", context: "ci/legacy", state: "SUCCESS" },
  { __typename: "CheckRun", name: "docs", status: "COMPLETED", conclusion: "SKIPPED" },
];
const LIST = JSON.stringify([
  { number: 12, title: "Fix login", headRefName: "fix/login", author: { login: "ann" }, isDraft: false, reviewDecision: "CHANGES_REQUESTED", statusCheckRollup: ROLLUP },
  { number: 9, title: "WIP", headRefName: "wip", author: { login: "bo" }, isDraft: true, reviewDecision: "", statusCheckRollup: [] },
]);

describe("parse", () => {
  it("reads each pull request, its review in words and its checks", () => {
    const l = parseList(LIST);
    expect(l.ok && l.prs[0]).toMatchObject({ number: 12, branch: "fix/login", author: "ann", draft: false, review: "changes requested" });
    expect(l.ok && l.prs[0].checks.map((c) => `${c.state} ${c.name}`)).toEqual(["pass test", "fail lint", "pending e2e", "pass ci/legacy", "skipped docs"]);
  });

  it("sums the checks up: failing first, then running, then passed", () => {
    const l = parseList(LIST);
    const checks = l.ok ? l.prs[0].checks : [];
    expect(checksText(checks)).toBe("✗ 1 failing");
    expect(checksText(checks.filter((c) => c.state !== "fail"))).toBe("● 1 running");
    expect(checksText(checks.filter((c) => c.state === "pass"))).toBe("✓ 2 passed");
    expect(checksText([])).toBe("no checks");
  });

  it("reads one pull request", () => {
    const d = parseDetail(JSON.stringify({ number: 12, title: "Fix login", body: "Closes #3", state: "OPEN", headRefName: "fix/login", baseRefName: "main", url: "https://github.com/o/r/pull/12", additions: 4, deletions: 1, statusCheckRollup: [] }));
    expect(d.ok && d.pr).toMatchObject({ state: "open", base: "main", added: 4, deleted: 1, body: "Closes #3" });
  });

  it("refuses output that is not the JSON asked for", () => {
    expect(parseList("{}")).toMatchObject({ ok: false });
    expect(parseDetail("[]")).toMatchObject({ ok: false });
    expect(parseDetail("nope")).toMatchObject({ ok: false });
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const KEY = `exec gh ${LIST_ARGS.join(" ")}`;

  it("runs gh in the agent's folder, and opens one", async () => {
    app = createDouble({ answers: { [KEY]: execOk(LIST), [`exec gh ${viewArgs(12).join(" ")}`]: execOk(JSON.stringify({ number: 12 })) } }).install();
    expect((await loadList("/p")).ok).toBe(true);
    expect((await loadDetail("/p", 12)).ok).toBe(true);
    expect(app.calls.map((c) => c.args[2])).toEqual([{ cwd: "/p" }, { cwd: "/p" }]);
  });

  it("says gh is missing, signed out, or refused, each with the fix", async () => {
    app = createDouble({ answers: { [KEY]: fail("`gh` was not found on this machine's PATH") } }).install();
    expect(await loadList("/p")).toMatchObject({ ok: false, fix: expect.stringContaining("https://cli.github.com") });
    app.answers[KEY] = execOk("", 4, "To get started with GitHub CLI, please run:  gh auth login");
    expect(await loadList("/p")).toMatchObject({ ok: false, why: "gh is not signed in to GitHub." });
    app.answers[KEY] = refuse("`pull-requests` may not run `gh`", 'add "gh" to [requires] spawn');
    expect(await loadList("/p")).toEqual({ ok: false, why: "`pull-requests` may not run `gh`", fix: 'add "gh" to [requires] spawn' });
  });

  it("says a folder has no GitHub repository", async () => {
    app = createDouble({ answers: { [KEY]: execOk("", 1, "none of the git remotes configured for this repository point to a known GitHub host") } }).install();
    expect(await loadList("/p")).toMatchObject({ ok: false, why: "This folder has no GitHub repository gh can find." });
  });
});
