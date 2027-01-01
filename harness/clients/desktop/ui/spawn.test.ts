// New agent's git logic under node, no dependency: `node --test harness/clients/desktop/ui/spawn.test.ts` (node 22.18+
// strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import { readFileSync } from "node:fs";
// @ts-ignore node resolves the .ts file itself
import { NAME_MAX, accountFolder, accountUnsure, accountNames, accountPick, accountProblem, accountTag, addedAccounts, agentProblem, asksBeforeStop, branchFor, branchProblem, commandLine, defaultName, branchGone, dropWorktreeArgs, isUsual, keyFrom, parseStatus, pickProblem, repoTopOf, needsRestart, parseBranches, parseHead, parseOrigin, resumeArgs, runFor, slug, strongest, uniqueName, unmergedOf, withoutLine, worktreeArgs, worktreeDir, worktreeFault, worktreePlan, worktreeRefusal, worktreeWords } from "./spawn.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

test("Stop asks while the agent works and while it waits for you", () => {
  eq((["stopped", "running", "working", "needs-you"] as const).map(asksBeforeStop), [false, false, true, true], "asks in working and needs-you only");
});

test("where an account's key comes from is said by its program or its variable, never by the command's other words", () => {
  eq(keyFrom(["gh", "auth", "token", "--user", "me-work"]), "key from gh", "a command");
  eq(keyFrom(["C:\\Program Files\\tools\\pass.exe", "show"]), "key from pass.exe", "a path, backslashes");
  eq(keyFrom(["/opt/bin/pass", "show"]), "key from pass", "a path");
  eq(keyFrom("$WORK_KEY"), "key from $WORK_KEY", "a variable");
  eq([keyFrom(undefined), keyFrom(null), keyFrom([])], ["", "", ""], "none");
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

test("a_worktrees_status_is_counted_field_by_field", () => {
  const read = (...fields: string[]) => parseStatus(fields.map((f) => `${f}\0`).join(""));
  eq(read("## fix...origin/fix [ahead 1]"), { dirty: 0, files: 0, folders: 0, sample: "", detached: false }, "clean");
  eq(read("## fix", " M a b.txt", "R  new name.txt", "?? old.txt", "?? c.txt").dirty, 3, "a rename's old path is no file of its own, whatever it looks like");
  eq(read("## HEAD (no branch)").detached, true, "detached");
  eq(read("## No commits yet on fix").detached, false, "no commit yet");
  eq(read("## fix", "!! node_modules/", "!! .env", "!! b.log"), { dirty: 0, files: 2, folders: 1, sample: ".env", detached: false }, "ignored: a file is named before a folder");
  eq(read("## fix", "!! node_modules/").sample, "node_modules/", "a folder when there is no file");
  eq(parseStatus(""), { dirty: 0, files: 0, folders: 0, sample: "", detached: false }, "nothing answered");
  eq(unmergedOf("fix/a"), ["rev-list", "--count", "refs/heads/fix/a", "--not", "HEAD"], "what git branch -d goes by");
  eq(branchGone("fatal: ambiguous argument 'refs/heads/fix': unknown revision or path not in the working tree.", "fix"), true, "no such branch");
  eq(branchGone("fatal: bad revision 'HEAD'", "fix"), false, "nothing checked out: not the branch");
  eq(branchGone("fatal: bad object refs/heads/fix", "fix"), false, "a broken repository");
});

test("deletes_question_says_what_goes_and_what_stays", () => {
  const clean = { dirty: 0, loose: 0, shared: 0, submodule: false, unseen: 0, holds: null, whole: true, files: 0, folders: 0, sample: "", more: false, sum: "", unmerged: 0 };
  const both = "Also remove its worktree and branch fix";
  const one = "Also remove its worktree";
  const says = (look: object, line: string | undefined, tick: string | undefined, dropBranch: boolean) =>
    eq(worktreeWords({ ...clean, ...look }, "fix"), { ...(line ? { line } : {}), ...(tick ? { tick } : {}), dropBranch }, line ?? "clean");
  says({}, undefined, both, true);
  says({ files: 2, folders: 1, sample: ".env" }, "2 files and 1 folder that git ignores, such as .env, go with its worktree for good.", both, true);
  says({ folders: 1, sample: "target/" }, "1 folder that git ignores, such as target/, goes with its worktree for good.", both, true);
  says({ unmerged: 3 }, "3 commits of branch fix are not merged, so the branch stays.", one, false);
  says({ unmerged: null }, "Branch fix is not there any more.", one, false);
  says({ files: 1, sample: ".env", unmerged: 1 }, "1 file that git ignores, such as .env, goes with its worktree for good. 1 commit of branch fix is not merged, so the branch stays.", one, false);
  says({ dirty: 4 }, "Its worktree stays: 4 files are not committed.", undefined, false);
  says({ loose: 2 }, "Its worktree stays: 2 commits in it are on no branch.", undefined, false);
  says({ submodule: true }, "Its worktree stays: it has a submodule, and git does not remove those.", undefined, false);
  says({ shared: 1 }, "Its worktree stays: 1 other session works in it.", undefined, false);
  says({ unseen: 2 }, "Its worktree stays: 2 files are marked so that git does not look at them (skip-worktree or assume-unchanged).", undefined, false);
  says({ holds: "x/clone in it is a repository of its own" }, "Its worktree stays: x/clone in it is a repository of its own.", undefined, false);
  says({ whole: false }, "Its worktree stays: it holds too many files to look through.", undefined, false);
  says({ dirty: 9000, more: true }, "Its worktree stays: more than 9000 files are not committed.", undefined, false);
  says({ files: 9000, sample: "a.log", more: true }, "more than 9000 files that git ignores, such as a.log, go with its worktree for good.", both, true);
  says({ dirty: 1, shared: 2, files: 9 }, "Its worktree stays: 1 file is not committed; 2 other sessions work in it.", undefined, false);
  says({ stays: "Its worktree is gone already.", unmerged: null }, "Its worktree is gone already.", undefined, false);
});

// One path rule in two copies (`worktreePath` is async and runs on this host; the dialog's preview is sync and may be
// for another machine): every case of `sessions.rs`'s `a_worktrees_folder_is_new_sessions` must hold here too.
test("New agent: the worktree's folder agrees with the host's worktree_dir", () => {
  // @ts-ignore node's URL and import.meta.url: the shell's tsconfig has no node types
  const rs: string = readFileSync(new URL("../../app/src/sessions.rs", import.meta.url), "utf8");
  // The test's body, to its closing brace: each case is an `assert_eq!(` over several lines (rustfmt), whose strings
  // are, in order, the four arguments of `d`, what it must answer, then the case's name.
  const body = /fn a_worktrees_folder_is_new_sessions\(\) \{([^]*?)\n    \}/.exec(rs)?.[1] ?? "";
  const cases = body.split("assert_eq!(").slice(1);
  if (cases.length < 5) throw new Error(`found ${cases.length} cases in sessions.rs`);
  for (const c of cases) {
    const t = [...c.matchAll(/"((?:[^"\\]|\\.)*)"|None/g)].map((m) => (m[1] === undefined ? undefined : JSON.parse(`"${m[1]}"`)));
    const [top, branch, at, home, want] = t as (string | undefined)[];
    eq(worktreeDir(top!, branch!, at, home), want, c.replace(/\s+/g, " ").trim());
  }
});

test("a_model_or_effort_not_listed_is_refused_with_the_list", () => {
  eq(pickProblem("Codex", "model", "gpt-9", ["gpt-5.3-codex", "o4"]), { why: "Codex has no model gpt-9", fix: "pass one of: gpt-5.3-codex, o4" }, "a model it does not list");
  eq(pickProblem("Codex", "effort", "extreme", ["low", "high"]), { why: "Codex has no effort extreme", fix: "pass one of: low, high" }, "an effort it does not list");
  eq(pickProblem("Pi", "model", "x", []), { why: "Pi takes no model here", fix: "leave it out" }, "a launcher that lists none");
  eq([pickProblem("Codex", "model", "o4", ["gpt-5.3-codex", "o4"]), pickProblem("Codex", "effort", "", ["low"]), pickProblem("Pi", "model", "", [])], [null, null, null], "a listed value, and none passed");
});

test("a_shell_name_is_not_an_agent", () => {
  eq(agentProblem("pwsh", ["claude", "codex"]), { why: "pwsh is no agent installed here", fix: "pass one of: claude, codex" }, "a shell's name, whatever [[shells]] lists");
  eq(agentProblem("pi", ["claude"]), { why: "pi is no agent installed here", fix: "pass one of: claude" }, "a launcher that is not installed");
  eq(agentProblem("", ["claude"]), { why: "no agent was passed", fix: "pass one of: claude" }, "none passed");
  eq(agentProblem("claude", []), { why: "claude is no agent installed here", fix: "ask the person to install an agent in Add-ons" }, "none installed");
  eq(agentProblem("codex", ["claude", "codex"]), null, "a found launcher's id");
});

test("a_worktrees_branch_is_always_checked_and_a_folder_that_is_no_repository_has_none", () => {
  const repo = { branches: ["main", "fix/a"], origin: ["feat/b"] };
  eq(worktreePlan(" fix/a ", repo), { branch: "fix/a", making: false }, "a branch that is here is checked out in the worktree");
  eq(worktreePlan("feat/b", repo), { branch: "feat/b", making: false }, "one on origin too");
  eq(worktreePlan("agent/new", repo), { branch: "agent/new", making: true }, "another is made from what is checked out");
  eq(worktreePlan("main", null), { refused: { why: "that folder is no repository, so no worktree", fix: "leave worktree out" } }, "no repository");
  for (const bad of ["a b", "-x", "a..b", "x.lock", "@", "--upload-pack=sh"]) {
    const r = worktreePlan(bad, { branches: [bad], origin: [] }) as { refused?: { why: string; fix: string } };
    if (!r.refused?.why.startsWith("worktree is no branch name: ") || r.refused.fix !== "pass another branch name") throw new Error(`${bad}: ${JSON.stringify(r)}`);
  }
  eq("refused" in worktreePlan("-x", null), true, "the name is checked before the repository is");
});

test("a_taken_name_of_80_characters_is_cut_so_that_its_number_fits", () => {
  const long = "n".repeat(NAME_MAX);
  eq([...uniqueName(long, [long])].length, NAME_MAX, "80 characters with its number");
  eq(uniqueName(long, [long]), `${"n".repeat(NAME_MAX - 2)} 2`, "the base is cut, the number kept");
  eq(uniqueName(long, [long, `${"n".repeat(NAME_MAX - 2)} 2`]), `${"n".repeat(NAME_MAX - 2)} 3`, "the next one");
  eq(uniqueName(`${"n".repeat(NAME_MAX - 3)} xy`, [`${"n".repeat(NAME_MAX - 3)} xy`]), `${"n".repeat(NAME_MAX - 3)} 2`, "no space is left before the number's own");
  eq([...uniqueName("日".repeat(NAME_MAX), ["日".repeat(NAME_MAX)])].length, NAME_MAX, "counted in characters, as the name's check counts");
});

test("gits_refusal_to_add_a_worktree_is_one_of_five_faults", () => {
  eq(
    ["fatal: 'main' is already checked out at 'C:/p/shop'", "fatal: 'x' is already used by worktree at 'D'", "fatal: a branch named 'x' already exists", "fatal: 'D' already exists", "fatal: invalid reference: x", "fatal: 'x y' is not a valid branch name", "boom"].map(worktreeFault),
    ["checked-out", "checked-out", "branch-exists", "folder-exists", "no-branch", "no-branch", "other"],
    "read from git's words",
  );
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
  eq([needsRestart({ run: "claude" }, { run: "claude", account: "Work" }), needsRestart({ account: "Work" }, { account: "Work" })], [true, false], "another account is a restart");
  eq(resumeArgs(["--resume", "{session}"], "abc"), ["--resume", "abc"], "resume");
  eq(resumeArgs(["--resume", "{session}"], undefined), [], "no session");
});

test("Accounts: who has one says nothing, a wrong row counts for none", () => {
  const rows = [{ agent: "claude", name: "Personal" }, { agent: "claude", name: "Work", folder: "~/.claude-work" }, { agent: "claude", name: "Client", folder: "~/.claude-work", why: "taken" }, { agent: "codex", name: "Mine" }];
  eq(addedAccounts(rows, "claude").map((a) => a.name), ["Work"], "the usual one's name and a wrong row are none");
  eq([accountTag(rows, "claude", undefined), accountTag(rows, "claude", "Work"), accountTag(rows, "codex", undefined), accountTag([], "claude", undefined)], ["Personal", "Work", "", ""], "said once there is another one");
  eq(accountUnsure({ usual: "~/.claude" }), null, "the usual folder is the person's");
  eq(accountUnsure({ usual: "~/.claude", unsure: "CLAUDE_CONFIG_DIR" }), "This is ~/.claude. Orrery was opened from a session on another account and cannot see a CLAUDE_CONFIG_DIR of your own: if you set one, open Orrery from outside its sessions.", "not known: said");
  eq(accountTag([], "claude", "Work"), "Work", "a process started on it says it, removed or not");
  eq([accountPick(rows, "claude", "Claude Code", "Work"), accountPick(rows, "claude", "Claude Code", "Personal")], [{ account: "Work" }, { account: "" }], "named; the usual one is no account of its own");
  eq(accountPick(rows, "claude", "Claude Code", "Client"), { refused: { why: "The account Client of Claude Code does not hold: taken", fix: "pass one of: Personal, Work; or leave account out" } }, "a wrong row is refused with why and the names there are");
  eq(accountPick(rows, "claude", "Claude Code", "Lab"), { refused: { why: "Claude Code has no account Lab in config-ade.toml", fix: "pass one of: Personal, Work; or leave account out" } }, "no row");
  eq(accountPick(rows, "codex", "Codex", "Mine"), { refused: { why: "Codex has one account here", fix: "leave account out" } }, "one account");
});

test("Accounts: one that is named and cannot be used has a reason, and none stands in for it", () => {
  const rows = [{ agent: "claude", name: "Personal" }, { agent: "claude", name: "Work", folder: "~/.claude-work" }, { agent: "claude", name: "Client", folder: "~/.claude-work", why: "taken." }];
  const why = (account: string, knows = true) => accountProblem(rows, "claude", "Claude Code", knows, account);
  eq([why(""), why("Personal"), why("Work"), why("", false)], [null, null, null, null], "the usual one, by its name too, and one that is there");
  eq(why("Lab"), "Claude Code has no account Lab in config-ade.toml", "gone");
  eq(why("Client"), "The account Client of Claude Code does not hold: taken", "broken");
  eq(why("Work", false), "Claude Code's extension does not know accounts", "the extension");
  eq(accountNames(rows, "claude"), "Personal, Work", "what can be passed");
  eq(["Usual", " usual ", "Usually"].map(isUsual), [true, true, false], "the usual one's word is nobody else's");
});

test("Accounts: the folder proposed is beside the usual one", () => {
  eq([accountFolder("~/.claude", "Work"), accountFolder("~/.pi/agent/", "Meridian, 2026"), accountFolder("~/.claude", "日本")], ["~/.claude-work", "~/.pi/agent-meridian-2026", "~/.claude-account"], "slugged");
  eq(accountFolder("~/.claude", "../x"), "~/.claude-x", "never in another place");
  eq(accountFolder("~/.claude", " "), "", "no name yet");
  eq(withoutLine("api", "Work", ["A_KEY"]), "api runs on Work, without A_KEY from your environment: that key would have paid instead.", "one");
  eq(withoutLine("api", "Work", ["A", "B"]), "api runs on Work, without A, B from your environment: those would have been used instead.", "several");
});

test("A folder's mark: done and exited come through, the strongest first (UX A7)", () => {
  eq(strongest(["running", "done"]), "done", "done over running: the bell's word");
  eq(strongest(["exited", "stopped"]), "exited", "a crashed session is not stopped");
  eq(strongest(["exited", "running"]), "running", "a live one over an exited one");
  eq(strongest(["done", "working", "needs-you"]), "needs-you", "needs you first");
  eq(strongest(["idle", "exited"]), "idle", "idle over exited");
  eq([strongest(["away", "running"]), strongest(["away", "stopped"])], ["running", "away"], "one that is known to run over one nobody can see");
  eq(strongest([]), "stopped", "an empty folder");
});
