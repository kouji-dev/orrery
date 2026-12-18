// Create pull request from the Changes dialog (`views/pr.ts`): the fields drafted from the commits, and each state
// the dialog draws: no gh, signed out, not pushed (Push first), a pull request already open, created. gh and git
// answer from the test double: nothing reaches GitHub.
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, fail, type Double } from "@getorrery/app/testing";
import { createPr, draftFrom, numberOf, parseLog, preparePr, prForm } from "../views/pr";

vi.mock("@getorrery/app/ui", () => {
  function signal<T>(v: T) {
    const read = () => v;
    read.set = (next: T) => void (v = next);
    return read;
  }
  return { signal };
});

const G = (args: string) => `exec git --no-optional-locks ${args}`;
const LOG = G("log --format=%s%x1f%b%x1e origin/main..HEAD");
/** Signed in, on `fix/login-page`, not pushed, two commits ahead of main. */
const ready = () => ({
  "exec gh auth status": execOk("", 0, "Logged in to github.com"),
  [G("rev-parse --abbrev-ref HEAD")]: execOk("fix/login-page\n"),
  [G("rev-parse --abbrev-ref --symbolic-full-name @{u}")]: execOk("", 128, "fatal: no upstream configured for branch 'fix/login-page'"),
  [G("symbolic-ref --short refs/remotes/origin/HEAD")]: execOk("origin/main\n"),
  [G("branch -r --format=%(refname:short)")]: execOk("origin/HEAD\norigin/main\norigin/develop\n"),
  [LOG]: execOk("Second\x1f\x1e\nFirst line\x1fWhy it matters\n\x1e\n"),
});
/** Pushed and tracked, in step with GitHub. */
const pushed = () => ({
  [G("rev-parse --abbrev-ref --symbolic-full-name @{u}")]: execOk("origin/fix/login-page\n"),
  [G("rev-list --count @{u}..HEAD")]: execOk("0\n"),
  "exec gh pr view fix/login-page --json number,url,state": execOk("", 1, 'no pull requests found for branch "fix/login-page"'),
});
const CREATE = "exec gh pr create --head fix/login-page --base main --title Login page --body - First line\n- Second";

describe("Create pull request", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("drafts the title and body from the commits, as gh --fill does", () => {
    const commits = parseLog("Second\x1f\x1e\nFirst line\x1fWhy it matters\n\x1e\n");
    expect(draftFrom("fix/login-page", commits)).toEqual({ title: "Login page", body: "- First line\n- Second" });
    expect(draftFrom("x", [{ subject: "One", body: "Body" }])).toEqual({ title: "One", body: "Body" });
    expect(numberOf("https://github.com/o/r/pull/42")).toBe(42);
  });

  it("opens prefilled: origin's default as the base, the other branches to pick, the commits' draft", async () => {
    app = createDouble({ answers: ready() }).install();
    const f = prForm(() => "/p");
    await f.start();
    expect(f.info()).toEqual({ branch: "fix/login-page", base: "main", bases: ["main", "develop"], upstream: false, unpushed: 0 });
    expect([f.base(), f.title(), f.body(), f.draft()]).toEqual(["main", "Login page", "- First line\n- Second", false]);
    expect(f.ahead()?.length).toBe(2);
    expect(f.ready()).toBe(true);
  });

  it("says how to get gh when it is missing, and how to sign in when signed out", async () => {
    app = createDouble({ answers: { ...ready(), "exec gh auth status": fail("`gh` was not found on this machine's PATH") } }).install();
    const f = prForm(() => "/p");
    await f.start();
    expect(f.problem()).toMatchObject({ why: "The GitHub CLI (gh) is not installed on this machine.", fix: expect.stringContaining("cli.github.com") });
    expect(f.ready()).toBe(false);
    app.answers["exec gh auth status"] = execOk("", 1, "You are not logged into any GitHub hosts. To log in, run: gh auth login");
    await f.start();
    expect(f.problem()).toMatchObject({ why: "gh is not signed in to GitHub.", fix: expect.stringContaining("gh auth login") });
  });

  it("a branch not on GitHub asks to push first; Push pushes with --set-upstream, then creates", async () => {
    app = createDouble({
      answers: {
        ...ready(),
        [G("rev-parse --show-toplevel")]: execOk("/p\n"),
        [G("remote")]: execOk("origin\n"),
        "exec git push --set-upstream origin fix/login-page": execOk(""),
        [CREATE]: execOk("https://github.com/o/r/pull/7\n"),
      },
    }).install();
    const f = prForm(() => "/p");
    await f.start();
    await f.create();
    expect(f.asking()).toBe(true);
    expect(app.calls.some((c) => c.fn === "exec" && (c.args[1] as string[])[1] === "create")).toBe(false);
    await f.push();
    expect(f.created()).toEqual({ number: 7, url: "https://github.com/o/r/pull/7" });
  });

  it("a branch with an open pull request shows that one instead of the form", async () => {
    app = createDouble({ answers: { ...ready(), ...pushed(), "exec gh pr view fix/login-page --json number,url,state": execOk(JSON.stringify({ number: 12, url: "https://github.com/o/r/pull/12", state: "OPEN" })) } }).install();
    const f = prForm(() => "/p");
    await f.start();
    expect(f.info()?.existing).toEqual({ number: 12, url: "https://github.com/o/r/pull/12" });
    expect(f.ready()).toBe(false);
    // A merged one is history: the form opens.
    app.answers["exec gh pr view fix/login-page --json number,url,state"] = execOk(JSON.stringify({ number: 3, url: "https://github.com/o/r/pull/3", state: "MERGED" }));
    expect(await preparePr("/p")).not.toHaveProperty("existing");
  });

  it("creates on a pushed branch, draft when asked, and answers its number and link", async () => {
    app = createDouble({ answers: { ...ready(), ...pushed(), [`${CREATE} --draft`]: execOk("Creating pull request…\nhttps://github.com/o/r/pull/8\n") } }).install();
    const f = prForm(() => "/p");
    await f.start();
    f.draft.set(true);
    await f.create();
    expect(f.asking()).toBe(false);
    expect(f.created()).toEqual({ number: 8, url: "https://github.com/o/r/pull/8" });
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
