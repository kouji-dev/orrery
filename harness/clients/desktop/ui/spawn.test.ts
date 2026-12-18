// New agent's git logic under node, no dependency: `node --test harness/clients/desktop/ui/spawn.test.ts` (node 22.18+
// strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import { readFileSync } from "node:fs";
// @ts-ignore node resolves the .ts file itself
import { asksBeforeStop, branchFor, branchProblem, commandLine, defaultName, dropWorktreeArgs, repoTopOf, needsRestart, parseBranches, parseHead, parseOrigin, resumeArgs, runFor, slug, strongest, uniqueName, worktreeArgs, worktreeDir, worktreeRefusal } from "./spawn.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

test("Stop asks while the agent works and while it waits for you", () => {
  eq((["stopped", "running", "working", "needs-you"] as const).map(asksBeforeStop), [false, false, true, true], "asks in working and needs-you only");
});

test("New agent: branch names git takes and refuses", () => {
  eq(branchProblem("fix/login"), null, "plain name");
  eq(branchProblem("feat/a.b_c-1"), null, "dots inside");
  for (const bad of ["", " ", "a b", "a..b", "-x", "x/", "x.lock", "a~1", "a:b", "@", "x.", ".hidden", "a/.b", "a//b", "a@{1}"])
    if (branchProblem(bad) === null) throw new Error(`accepted ${JSON.stringify(bad)}`);
  eq(slug("fix/login bug"), "fix-login-bug", "slug");
  eq(slug("///"), "branch", "empty slug");
});

test("New agent: the worktree's folder", () => {
  eq(worktreeDir("C:/p/shop", "fix/login"), "C:/p/shop-worktrees/fix-login", "forward slashes");
  eq(worktreeDir("C:\\p\\shop\\", "x"), "C:\\p\\shop-worktrees\\x", "backslashes");
  eq(worktreeDir("/home/me/api", "main"), "/home/me/api-worktrees/main", "posix");
  eq(worktreeDir("C:/p/shop", "fix/a", "{repo}-wt"), "C:/p/shop-wt/fix-a", "[new-session] worktrees with {repo}");
  eq(worktreeDir("C:/p/shop", "x", "~/wt/", "C:\\Users\\me\\"), "C:\\Users\\me/wt/x", "~ is the home folder");
  eq(worktreeDir("C:\\p\\shop", "x", "D:\\wt"), "D:\\wt\\x", "a drive, backslashes");
  eq(worktreeDir("C:/p/shop", "x", " "), "C:/p/shop-worktrees/x", "blank: the default");
});

test("Delete session: removing its worktree (audit A18)", () => {
  eq(repoTopOf("C:/p/shop/.git\n"), "C:/p/shop", "the main repository's top");
  eq(repoTopOf("C:\\p\\shop\\.git"), "C:\\p\\shop", "backslashes");
  eq(repoTopOf("/srv/shop.git"), null, "a bare repository: none");
  eq(repoTopOf(""), null, "nothing answered");
  eq(dropWorktreeArgs("C:/p/shop-worktrees/fix", "fix"), [["worktree", "remove", "C:/p/shop-worktrees/fix"], ["branch", "-d", "fix"]], "never --force, never -D");
  eq(dropWorktreeArgs("C:/w", undefined), [["worktree", "remove", "C:/w"]], "no branch: the worktree only");
});

// One path rule in two copies (`worktreePath` is async and runs on this host; the dialog's preview is sync and may be
// for another machine): every case of `sessions.rs`'s `a_worktrees_folder_is_new_sessions` must hold here too.
test("New agent: the worktree's folder agrees with the host's worktree_dir", () => {
  // @ts-ignore node's URL and import.meta.url: the shell's tsconfig has no node types
  const rs: string = readFileSync(new URL("../../app/src/sessions.rs", import.meta.url), "utf8");
  const lines = rs.split("\n").filter((l) => l.trim().startsWith("assert_eq!(d("));
  if (lines.length < 5) throw new Error(`found ${lines.length} cases in sessions.rs`);
  for (const l of lines) {
    const t = [...l.matchAll(/"((?:[^"\\]|\\.)*)"|None/g)].map((m) => (m[1] === undefined ? undefined : JSON.parse(`"${m[1]}"`)));
    const [top, branch, at, home, want] = t as (string | undefined)[];
    eq(worktreeDir(top!, branch!, at, home), want, `${l.trim()}`);
  }
});

test("New agent: [new-session] branch and run", () => {
  eq(branchFor("agent/{name}", "Fix Login"), "agent/fix-login", "{name} slugged");
  eq(branchFor("agent/{name}", " "), "", "no name typed: waits");
  eq(branchFor("wip", ""), "wip", "no {name}: as it is");
  eq(branchFor(undefined, "x"), "", "unset: nothing proposed");
  eq(runFor("claude", ["claude"], ["bash"]), { agent: "claude" }, "a launcher");
  eq(runFor("bash", ["claude"], ["bash"]), { shell: "bash" }, "a shell");
  eq(runFor("pi", ["claude"], ["bash"]), null, "gone: the default shell");
});

test("New agent: git argv and its answers parsed", () => {
  eq(worktreeArgs("D", "b", true), ["worktree", "add", "D", "b"], "existing branch");
  eq(worktreeArgs("D", "b", false), ["worktree", "add", "-b", "b", "D"], "new branch");
  eq(parseHead("C:/p/shop\nmain\n"), { top: "C:/p/shop", branch: "main" }, "head");
  eq(parseHead(""), null, "not a repository");
  eq(parseBranches("main\r\n  fix/a\n\n"), ["main", "fix/a"], "branches");
  eq(parseOrigin("origin\norigin/HEAD\norigin/main\norigin/fix/b\nfork/x\n", ["main"]), ["fix/b"], "origin's branches not here yet");
});

test("New agent: git's refusals say what to do", () => {
  if (!worktreeRefusal("fatal: 'main' is already checked out at 'C:/p/shop'", "D", "main").includes("checked out in another folder")) throw new Error("checked out");
  if (!worktreeRefusal("fatal: a branch named 'x' already exists", "D", "x").includes("pick it from the list")) throw new Error("branch exists");
  if (!worktreeRefusal("fatal: 'D' already exists", "D", "x").includes("remove that folder")) throw new Error("path exists");
  if (!worktreeRefusal("boom", "D", "x").includes("boom")) throw new Error("git's words");
});

test("New agent: the command line in the footer", () => {
  eq(commandLine(["claude", "--settings", "{".repeat(40), "--model", "opus"]), "claude --settings … --model opus", "long argument elided");
  eq(commandLine(["codex", "--config", "model_reasoning_effort=high"]), "codex --config model_reasoning_effort=high", "plain");
  eq(commandLine(["x", "a b", ""]), 'x "a b" ""', "quoted");
});

test("New agent: a session's name when none is typed", () => {
  eq(uniqueName("shell", ["shell", "shell 2"]), "shell 3", "unique");
  eq(uniqueName("api", ["shell"]), "api", "free");
  eq(defaultName("", "C:/Users/me", "pwsh", []), "pwsh", "home: the shell's name");
  eq(defaultName("C:/Users/me/", "C:/Users/me", "shell", ["shell"]), "shell 2", "home typed");
  eq(defaultName("C:\\code\\payments", "C:/Users/me", "shell", ["payments"]), "payments 2", "the directory's last part");
});

test("New agent: what restarts a running session, and resume's arguments", () => {
  eq(needsRestart({ dir: "C:/a" }, { dir: "C:\\a\\" }), false, "same directory");
  eq(needsRestart({ dir: "C:/a", run: "claude" }, { dir: "C:/a" }), true, "an agent no more");
  eq(needsRestart({ branch: "main" }, { branch: "main", shell: undefined }), false, "nothing that runs changed");
  eq(resumeArgs(["--resume", "{session}"], "abc"), ["--resume", "abc"], "resume");
  eq(resumeArgs(["--resume", "{session}"], undefined), [], "no session");
});

test("A folder's mark: done and exited come through, the strongest first (UX A7)", () => {
  eq(strongest(["running", "done"]), "done", "done over running: the bell's word");
  eq(strongest(["exited", "stopped"]), "exited", "a crashed session is not stopped");
  eq(strongest(["exited", "running"]), "running", "a live one over an exited one");
  eq(strongest(["done", "working", "needs-you"]), "needs-you", "needs you first");
  eq(strongest(["idle", "exited"]), "idle", "idle over exited");
  eq(strongest([]), "stopped", "an empty folder");
});
