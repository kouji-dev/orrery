import { afterEach, describe, expect, it, vi } from "vitest";
import { FOLLOW_DELAY, follower } from "@getorrery/app";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  agentsIn,
  checkoutPr,
  checkoutPrInWorktree,
  worktreePath,
  checksText,
  CHECK_POLL_MS,
  openCheck,
  pending,
  commitsAhead,
  createPr,
  DIRTY_ARGS,
  draftFrom,
  LIST_ARGS,
  listArgs,
  loadDetail,
  loadList,
  openOnGitHub,
  parseDetail,
  parseList,
  parseLog,
  prepareCreate,
  pushBranch,
  viewArgs,
} from "../views/prs";

const ROLLUP = [
  { __typename: "CheckRun", name: "test", status: "COMPLETED", conclusion: "SUCCESS" },
  { __typename: "CheckRun", name: "lint", status: "COMPLETED", conclusion: "FAILURE" },
  { __typename: "CheckRun", name: "e2e", status: "IN_PROGRESS", conclusion: "" },
  { __typename: "StatusContext", context: "ci/legacy", state: "SUCCESS" },
  { __typename: "CheckRun", name: "docs", status: "COMPLETED", conclusion: "SKIPPED" },
];
const LIST = JSON.stringify([
  { number: 12, title: "Fix login", headRefName: "fix/login", author: { login: "ann" }, isDraft: false, reviewDecision: "CHANGES_REQUESTED", reviewRequests: [{ __typename: "User", login: "cy" }, { __typename: "Team", name: "core" }], statusCheckRollup: ROLLUP },
  { number: 9, title: "WIP", headRefName: "wip", author: { login: "bo" }, isDraft: true, reviewDecision: "", statusCheckRollup: [] },
]);

describe("parse", () => {
  it("reads each pull request, its review in words and its checks", () => {
    const l = parseList(LIST);
    expect(l.ok && l.prs[0]).toMatchObject({ number: 12, branch: "fix/login", author: "ann", draft: false, review: "changes requested", reviewers: ["cy", "core"] });
    expect(l.ok && l.prs[1].reviewers).toEqual([]);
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

describe("filters, links, open and check out", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("lists all, mine, or the ones asking my review", () => {
    expect(listArgs("all")).toEqual(LIST_ARGS);
    expect(listArgs("mine").slice(-2)).toEqual(["--author", "@me"]);
    expect(listArgs("review").slice(-2)).toEqual(["--search", "review-requested:@me"]);
  });

  it("keeps each check's link", () => {
    const d = parseDetail(JSON.stringify({ number: 1, statusCheckRollup: [{ name: "ci", conclusion: "SUCCESS", detailsUrl: "https://ci/1" }, { context: "old", state: "PENDING", targetUrl: "https://ci/2" }, { name: "x", conclusion: "" }] }));
    expect(d.ok && d.pr.checks).toEqual([{ name: "ci", state: "pass", url: "https://ci/1" }, { name: "old", state: "pending", url: "https://ci/2" }, { name: "x", state: "pending" }]);
  });

  it("opens one on GitHub with gh", async () => {
    app = createDouble({ answers: { "exec gh pr view 12 --web": execOk("") } }).install();
    expect(await openOnGitHub("/p", 12)).toEqual({ ok: true });
  });

  it("checks one out on a clean folder, and refuses over changes not committed without running gh", async () => {
    const DIRTY = `exec git ${DIRTY_ARGS.join(" ")}`;
    app = createDouble({ answers: { [DIRTY]: execOk(" M src/a.ts\n"), "exec gh pr checkout 12": execOk("") } }).install();
    expect(await checkoutPr("/p", 12)).toMatchObject({ ok: false, fix: expect.stringContaining("stash") });
    expect(app.calls.some((c) => c.args[0] === "gh")).toBe(false);
    app.answers[DIRTY] = execOk("");
    expect(await checkoutPr("/p", 12)).toEqual({ ok: true });
  });
});

describe("creating a pull request", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const G = (args: string) => `exec git --no-optional-locks ${args}`;
  const ready = () => ({
    "exec gh auth status": execOk("", 0, "Logged in to github.com"),
    [G("rev-parse --abbrev-ref HEAD")]: execOk("fix/login-page\n"),
    [G("rev-parse --abbrev-ref --symbolic-full-name @{u}")]: execOk("", 128, "fatal: no upstream configured for branch 'fix/login-page'"),
    [G("symbolic-ref --short refs/remotes/origin/HEAD")]: execOk("origin/main\n"),
    [G("branch -r --format=%(refname:short)")]: execOk("origin\norigin/HEAD\norigin/main\norigin/develop\norigin/fix/login-page\n"),
  });

  it("reads the branch, origin's default as the base, the other branches, and no upstream", async () => {
    app = createDouble({ answers: ready() }).install();
    expect(await prepareCreate("/p")).toEqual({ ok: true, info: { branch: "fix/login-page", base: "main", bases: ["main", "develop"], upstream: false } });
  });

  it("refuses without gh, signed out, or on a detached HEAD, each with what to do", async () => {
    app = createDouble({ answers: { ...ready(), "exec gh auth status": fail("`gh` was not found on this machine's PATH") } }).install();
    expect(await prepareCreate("/p")).toMatchObject({ ok: false, fix: expect.stringContaining("cli.github.com") });
    app.answers["exec gh auth status"] = execOk("", 1, "You are not logged into any GitHub hosts. To log in, run: gh auth login");
    expect(await prepareCreate("/p")).toMatchObject({ ok: false, why: "gh is not signed in to GitHub." });
    app.answers["exec gh auth status"] = execOk("");
    app.answers[G("rev-parse --abbrev-ref HEAD")] = execOk("HEAD\n");
    expect(await prepareCreate("/p")).toMatchObject({ ok: false, fix: expect.stringContaining("git switch -c") });
  });

  it("reads the commits ahead of the base and drafts the title and body from them", async () => {
    const LOG = G("log --format=%s%x1f%b%x1e origin/main..HEAD");
    app = createDouble({ answers: { [LOG]: execOk("Second\x1f\x1e\nFirst line\x1fWhy it matters\n\x1e\n") } }).install();
    const r = await commitsAhead("/p", "main");
    expect(r).toEqual({ ok: true, commits: [{ subject: "Second", body: "" }, { subject: "First line", body: "Why it matters" }] });
    expect(draftFrom("fix/login-page", r.ok ? r.commits : [])).toEqual({ title: "Login page", body: "- First line\n- Second" });
    expect(draftFrom("x", [{ subject: "One", body: "Body" }])).toEqual({ title: "One", body: "Body" });
    expect(parseLog("")).toEqual([]);
    app.answers[LOG] = execOk("", 128, "fatal: ambiguous argument 'origin/main..HEAD': unknown revision");
    expect(await commitsAhead("/p", "main")).toMatchObject({ ok: false, fix: expect.stringContaining("git fetch origin main") });
  });

  it("pushes with --set-upstream to origin", async () => {
    app = createDouble({ answers: { "exec git push --set-upstream origin fix/x": execOk("") } }).install();
    expect(await pushBranch("/p", "fix/x")).toEqual({ ok: true });
    app.answers["exec git push --set-upstream origin fix/x"] = execOk("", 1, "error: failed to push some refs");
    expect(await pushBranch("/p", "fix/x")).toMatchObject({ ok: false, why: "failed to push some refs" });
  });

  it("creates with gh naming the head, draft when asked, and answers its address", async () => {
    const pr = { branch: "fix/x", base: "main", title: " Fix x ", body: "- a", draft: true, ahead: 2 };
    const KEY = "exec gh pr create --head fix/x --base main --title Fix x --body - a --draft";
    app = createDouble({ answers: { [KEY]: execOk("Creating pull request…\nhttps://github.com/o/r/pull/7\n") } }).install();
    expect(await createPr("/p", pr)).toEqual({ ok: true, url: "https://github.com/o/r/pull/7" });
    app.answers[KEY] = execOk("", 1, 'a pull request for branch "fix/x" into branch "main" already exists');
    expect(await createPr("/p", pr)).toMatchObject({ ok: false, fix: expect.stringContaining("list") });
  });

  it("refuses with nothing ahead, no title or no base before gh runs", async () => {
    app = createDouble().install();
    const pr = { branch: "fix/x", base: "main", title: "T", body: "", draft: false, ahead: 0 };
    expect(await createPr("/p", pr)).toMatchObject({ ok: false, why: "fix/x has no commits that main does not have." });
    expect(await createPr("/p", { ...pr, ahead: 1, title: " " })).toMatchObject({ ok: false, why: "A pull request needs a title." });
    expect(await createPr("/p", { ...pr, ahead: 1, base: "" })).toMatchObject({ ok: false, why: "No base branch is picked." });
    expect(app.calls).toEqual([]);
  });
});


describe("following the folder (audit P2)", () => {
  afterEach(() => vi.useRealTimers());

  it("runs gh pr list once for a burst of folder changes, and drops an answer for a folder left", async () => {
    vi.useFakeTimers();
    let dir: string | undefined = "C:/a";
    const pending: Array<() => void> = [];
    const read = vi.fn((d: string) => new Promise<string>((r) => pending.push(() => r(d))));
    const apply = vi.fn();
    const f = follower(() => dir, read, apply);
    for (const d of ["C:/b", "C:/c"]) {
      f.changed();
      dir = d;
    }
    f.changed();
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY - 1);
    expect(read).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(read.mock.calls).toEqual([["C:/c"]]);
    dir = "C:/d";
    pending[0]();
    await vi.advanceTimersByTimeAsync(0);
    expect(apply).not.toHaveBeenCalled();
    void f.now();
    pending[1]();
    await vi.advanceTimersByTimeAsync(0);
    expect(apply).toHaveBeenCalledWith("C:/d", "C:/d");
    // Gone: a change pending is never read.
    f.changed();
    f.stop();
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(read).toHaveBeenCalledTimes(2);
  });
});

describe("checks (audit B22)", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const URL = "https://github.com/o/r/actions/runs/1";

  it("is pending while any check runs", () => {
    expect(pending([{ checks: [{ name: "a", state: "pass" }] }])).toBe(false);
    expect(pending([{ checks: [{ name: "a", state: "pass" }] }, { checks: [{ name: "b", state: "pending" }] }])).toBe(true);
    expect(CHECK_POLL_MS).toBeGreaterThanOrEqual(10_000);
  });

  it("opens a check's page beside the session, else in the browser, else copies it", async () => {
    app = createDouble().install();
    expect(await openCheck(URL)).toBe("page");
    expect(app.calls[0]).toEqual({ fn: "run", args: ["browser.open-page", { url: URL }] });

    app.answers["run browser.open-page"] = fail("no such command");
    expect(await openCheck(URL)).toBe("browser");

    app.answers[`openUrl ${URL}`] = refuse("links are not declared", "add ui = [\"links\"]");
    expect(await openCheck(URL)).toBe("copied");

    app.answers["run clipboard"] = fail("no clipboard");
    expect(await openCheck(URL)).toMatchObject({ why: expect.stringContaining(URL) });
  });
});

describe("check out in a new worktree (audit B21)", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const LIST = "exec git --no-optional-locks worktree list --porcelain";
  const ADD = "exec git worktree add --detach -- C:/w/shop-fix-login";
  const agent = (id: string, cwd: string, state: "running" | "exited" = "running") => ({ id, name: id, command: "claude", args: [], cwd, machine: "local", state });

  it("names the folder beside the main checkout after the branch", () => {
    expect(worktreePath("C:/w/shop", "fix/login")).toBe("C:/w/shop-fix-login");
    expect(worktreePath("C:\\w\\shop", "a b")).toBe("C:\\w\\shop-a-b");
  });

  it("says which running agents work in a folder, slashes and case aside", () => {
    const list = [agent("a", "C:\\W\\shop\\"), agent("b", "C:/w/shop", "exited"), agent("c", "C:/w/other")];
    expect(agentsIn("c:/w/shop", list).map((a) => a.id)).toEqual(["a"]);
  });

  it("adds a detached worktree, checks the pull request out inside it with gh, then opens New agent there", async () => {
    app = createDouble({
      answers: {
        [LIST]: execOk("worktree C:/w/shop\nHEAD abc\nbranch refs/heads/main\n\nworktree C:/w/shop-x\nHEAD def\nbranch refs/heads/x\n"),
        [ADD]: execOk(""),
        "exec gh pr checkout 12": execOk(""),
      },
    }).install();
    expect(await checkoutPrInWorktree("C:/w/shop-x", 12, "fix/login")).toEqual({ ok: true, path: "C:/w/shop-fix-login", agent: true });
    expect(app.calls.find((c) => c.fn === "exec" && c.args[0] === "gh")!.args[2]).toEqual({ cwd: "C:/w/shop-fix-login" });
    expect(app.calls.at(-1)).toEqual({ fn: "run", args: ["agent.new", ["C:/w/shop-fix-login"]] });
    // The session's own folder is never checked out.
    expect(app.calls.some((c) => c.fn === "exec" && c.args[0] === "gh" && (c.args[2] as { cwd: string }).cwd === "C:/w/shop-x")).toBe(false);
  });

  it("says git's refusal of the folder, and a worktree made where gh failed, each with what to do", async () => {
    app = createDouble({ answers: { [LIST]: execOk("worktree C:/w/shop\n"), [ADD]: execOk("", 128, "fatal: 'C:/w/shop-fix-login' already exists") } }).install();
    expect(await checkoutPrInWorktree("C:/w/shop", 12, "fix/login")).toMatchObject({ ok: false, why: "'C:/w/shop-fix-login' already exists", fix: expect.stringContaining("check out here instead") });
    app.answers[ADD] = execOk("");
    app.answers["exec gh pr checkout 12"] = execOk("", 1, "not logged in");
    expect(await checkoutPrInWorktree("C:/w/shop", 12, "fix/login")).toMatchObject({ ok: false, why: expect.stringContaining("C:/w/shop-fix-login was made"), fix: expect.stringContaining("remove it in Worktrees") });
  });
});
