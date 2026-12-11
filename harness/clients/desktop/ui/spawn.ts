// New session's logic, with no drawing and no imports (node runs it as it is, `spawn.test.ts`): a branch name's
// check, the new worktree's folder, the git argv the host runs, git's refusals in words that say what to do, and a
// session's name, shell and restart rules, and its lifecycle's (a state, Continue's arguments). Starting a terminal
// needs the shell's modules: `lifecycle.ts`.

/** What `git branch --list`, `rev-parse` and `worktree add` may be asked through the host (`orrery.git`). */
export const BRANCHES = ["branch", "--list", "--format=%(refname:short)"];
/** The remotes' branches (`origin/main`, one a line). A host from before it refuses: no Origin group then. */
export const REMOTES = ["branch", "--list", "--remotes", "--format=%(refname:short)"];
/** Answers two lines: the repository's top folder, then the branch checked out (`HEAD` when detached). */
export const HEAD = ["rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"];

/** Why `name` cannot be a branch (git's `check-ref-format` rules, the common ones), or null when it can. */
export function branchProblem(name: string): string | null {
  const n = name.trim();
  if (!n) return "Type the new branch's name, like fix/login.";
  if (n === "@" || n === "HEAD") return `\`${n}\` is not a branch name: type another.`;
  if (/[\s~^:?*[\\\x00-\x1f\x7f]/.test(n)) return `A branch name has no spaces or any of ~ ^ : ? * [ \\: type it without them.`;
  if (n.includes("..") || n.includes("//") || n.includes("@{")) return "A branch name has no `..`, `//` or `@{`: type another.";
  if (n.startsWith("-") || n.startsWith("/") || n.endsWith("/") || n.endsWith(".") || n.endsWith(".lock"))
    return "A branch name does not start with - or /, nor end with /, . or .lock: type another.";
  if (n.split("/").some((part) => part.startsWith("."))) return "No part of a branch name starts with a dot: type another.";
  return null;
}

/** `fix/login bug` -> `fix-login-bug`: one folder name for a branch. */
export function slug(branch: string): string {
  return branch.trim().replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[-.]+|[-.]+$/g, "") || "branch";
}

/** The new worktree's folder: `<repo>/../<repo>-worktrees/<branch>`, beside the repository, never inside it; or
 *  `<where>/<branch>` for `[new-session] worktrees` (`{repo}`: the repository's folder, a leading `~`: `home`). */
export function worktreeDir(top: string, branch: string, where?: string, home = ""): string {
  const t = top.replace(/[\\/]+$/, "");
  if (where?.trim()) {
    const w = where.trim().split("{repo}").join(t).replace(/^~(?=$|[\\/])/, home.replace(/[\\/]+$/, "")).replace(/[\\/]+$/, "");
    return [w, slug(branch)].join(w.includes("\\") && !w.includes("/") ? "\\" : "/");
  }
  const sep = t.includes("\\") && !t.includes("/") ? "\\" : "/";
  const at = Math.max(t.lastIndexOf("/"), t.lastIndexOf("\\"));
  const parent = at > 0 ? t.slice(0, at) : t;
  const name = t.slice(at + 1) || "repo";
  return [parent, `${name}-worktrees`, slug(branch)].join(sep);
}

/** `[new-session] branch` with `{name}` as the session's name slugged; "" while it needs a name none is typed. */
export function branchFor(template: string | undefined, name: string): string {
  if (!template?.trim()) return "";
  if (!template.includes("{name}")) return template.trim();
  return name.trim() ? template.trim().split("{name}").join(slug(name).toLowerCase()) : "";
}

/** `[new-session] run` against what is here: a found launcher's id is an agent, a `[[shells]]` name a shell; anything
 *  else (unset, gone, not installed) is null: the default shell. */
export function runFor(run: string | undefined, launchers: string[], shells: string[]): { agent: string } | { shell: string } | null {
  if (!run) return null;
  if (launchers.includes(run)) return { agent: run };
  return shells.includes(run) ? { shell: run } : null;
}

/** `git worktree add`'s argv: an existing branch is checked out there; a new one is made from what is checked out. */
export function worktreeArgs(dir: string, branch: string, existing: boolean): string[] {
  return existing ? ["worktree", "add", dir, branch] : ["worktree", "add", "-b", branch, dir];
}

/** `rev-parse`'s answer: the top folder and the branch, or null when the folder is not a repository. */
export function parseHead(out: string): { top: string; branch: string } | null {
  const [top, branch] = out.split(/\r?\n/).map((l) => l.trim());
  return top && branch ? { top, branch } : null;
}

/** `branch --list`'s answer: one name a line, blanks dropped. */
export function parseBranches(out: string): string[] {
  return out.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
}

/** `REMOTES`' answer as origin's branch names with no `origin/`: never its `HEAD`, another remote's, or one in `local`. */
export function parseOrigin(out: string, local: string[]): string[] {
  return parseBranches(out)
    .filter((l) => l.startsWith("origin/") && l !== "origin/HEAD")
    .map((l) => l.slice(7))
    .filter((b) => !local.includes(b));
}

/** git's refusal to add a worktree, said with what to do; git's own words when it is none of these. */
export function worktreeRefusal(err: string, dir: string, branch: string): string {
  const e = err.toLowerCase();
  if (/already checked out|is already used by worktree|already used by worktree/.test(e))
    return `${branch} is checked out in another folder already: pick another branch, type a new one, or turn New worktree off and open that folder.`;
  if (e.includes("already exists") && e.includes("branch"))
    return `A branch named ${branch} exists already: pick it from the list instead of typing it.`;
  if (e.includes("already exists"))
    return `${dir} exists already: remove that folder, or pick another branch.`;
  if (e.includes("invalid reference") || e.includes("not a valid branch name"))
    return `git does not take ${branch} as a branch: pick one from the list, or type another name.`;
  return `git could not add the worktree: ${err.trim() || "no reason given"}. Fix that, then Start again.`;
}

/** What will run, for the footer: an argument with spaces quoted, one over 32 characters (Claude Code's hooks) as `…`. */
export function commandLine(parts: string[]): string {
  return parts.map((a) => (a.length > 32 ? "…" : /\s/.test(a) || !a ? `"${a}"` : a)).join(" ");
}

/** The system's shells, tried in order until one is on PATH. Elsewhere `sh` starts `$SHELL`. */
export function systemShells(windows: boolean): [string, string[]][] {
  return windows ? [["pwsh", ["-NoLogo"]], ["powershell", ["-NoLogo"]], ["cmd", []]] : [["sh", ["-c", 'exec "${SHELL:-bash}"']]];
}

/** `base`, else `base 2`, `base 3`… : the first not in `taken`. */
export function uniqueName(base: string, taken: string[]): string {
  if (!taken.includes(base)) return base;
  let n = 2;
  while (taken.includes(`${base} ${n}`)) n++;
  return `${base} ${n}`;
}

/** A new session's name when none is typed: the directory's last part, or `fallback` (the shell's or agent's) at home. */
export function defaultName(dir: string, home: string, fallback: string, taken: string[]): string {
  const d = dir.trim().replace(/[\\/]+$/, "");
  const last = d && d !== home.replace(/[\\/]+$/, "") ? d.slice(Math.max(d.lastIndexOf("/"), d.lastIndexOf("\\")) + 1) : "";
  return uniqueName(last || fallback, taken);
}

/** What a running session's terminal must restart for: a new directory, branch, shell or program. */
export interface Runs {
  dir?: string;
  branch?: string;
  shell?: string;
  run?: string;
}
export function needsRestart(was: Runs, now: Runs): boolean {
  const same = (a?: string, b?: string) => (a ?? "").replace(/\\/g, "/").replace(/\/+$/, "") === (b ?? "").replace(/\\/g, "/").replace(/\/+$/, "");
  return !same(was.dir, now.dir) || !same(was.branch, now.branch) || !same(was.shell, now.shell) || !same(was.run, now.run);
}

/** A launcher's `resume` template with the CLI's session id put in (`{session}`). */
export function resumeArgs(template: string[] | undefined, session: string | undefined): string[] {
  return session && template?.length ? template.map((a) => a.split("{session}").join(session)) : [];
}

/** A session's state (plan 61): no terminal is `stopped`; the node's `done` and `running` are `running`. */
export type Run = "stopped" | "running" | "working" | "needs-you";
/** A live terminal's state (`app/state.js`'s `Status`) as a session's. */
export function runOf(status: string): Run {
  return status === "working" || status === "needs-you" ? status : "running";
}
const RANK: Run[] = ["stopped", "running", "working", "needs-you"];
/** A folder's state: its sessions' strongest (needs you > working > running > stopped). */
export function strongest(runs: Run[]): Run {
  return runs.reduce<Run>((a, b) => (RANK.indexOf(b) > RANK.indexOf(a) ? b : a), "stopped");
}
/** What Continue adds: `resume` with the CLI's session id when the session has one, else the launcher's `continue`. */
export function continueArgs(cont: string[] | undefined, resume: string[] | undefined, session: string | undefined): string[] {
  const r = resumeArgs(resume, session);
  return r.length ? r : (cont ?? []);
}

/** Throws when a lifecycle case is wrong; `lifecycle.test.ts` runs it. */
export function lifecycleCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  eq(runOf("working"), "working", "working");
  eq(runOf("needs-you"), "needs-you", "needs you");
  eq(runOf("done"), "running", "done is running");
  eq(runOf("running"), "running", "running");
  eq(strongest([]), "stopped", "an empty folder");
  eq(strongest(["running", "stopped"]), "running", "running over stopped");
  eq(strongest(["working", "needs-you", "running"]), "needs-you", "needs you first");
  eq(strongest(["running", "working"]), "working", "working over running");
  eq(continueArgs(["--continue"], ["--resume", "{session}"], undefined), ["--continue"], "continue");
  eq(continueArgs(["--continue"], ["--resume", "{session}"], "abc"), ["--resume", "abc"], "resume with the session id");
  eq(continueArgs(undefined, ["--resume", "{session}"], undefined), [], "no continue");
  eq(continueArgs(["resume", "--last"], undefined, "abc"), ["resume", "--last"], "no resume template");
}

/** Throws when a case is wrong; `spawn.test.ts` runs it. */
export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  eq(branchProblem("fix/login"), null, "plain name");
  eq(branchProblem("feat/a.b_c-1"), null, "dots inside");
  for (const bad of ["", " ", "a b", "a..b", "-x", "x/", "x.lock", "a~1", "a:b", "@", "x.", ".hidden", "a/.b", "a//b", "a@{1}"])
    if (branchProblem(bad) === null) throw new Error(`accepted ${JSON.stringify(bad)}`);
  eq(slug("fix/login bug"), "fix-login-bug", "slug");
  eq(slug("///"), "branch", "empty slug");
  eq(worktreeDir("C:/p/shop", "fix/login"), "C:/p/shop-worktrees/fix-login", "forward slashes");
  eq(worktreeDir("C:\\p\\shop\\", "x"), "C:\\p\\shop-worktrees\\x", "backslashes");
  eq(worktreeDir("/home/me/api", "main"), "/home/me/api-worktrees/main", "posix");
  eq(worktreeDir("C:/p/shop", "fix/a", "{repo}-wt"), "C:/p/shop-wt/fix-a", "[new-session] worktrees with {repo}");
  eq(worktreeDir("C:/p/shop", "x", "~/wt/", "C:\\Users\\me\\"), "C:\\Users\\me/wt/x", "~ is the home folder");
  eq(worktreeDir("C:\\p\\shop", "x", "D:\\wt"), "D:\\wt\\x", "a drive, backslashes");
  eq(worktreeDir("C:/p/shop", "x", " "), "C:/p/shop-worktrees/x", "blank: the default");
  eq(branchFor("agent/{name}", "Fix Login"), "agent/fix-login", "{name} slugged");
  eq(branchFor("agent/{name}", " "), "", "no name typed: waits");
  eq(branchFor("wip", ""), "wip", "no {name}: as it is");
  eq(branchFor(undefined, "x"), "", "unset: nothing proposed");
  eq(runFor("claude", ["claude"], ["bash"]), { agent: "claude" }, "a launcher");
  eq(runFor("bash", ["claude"], ["bash"]), { shell: "bash" }, "a shell");
  eq(runFor("pi", ["claude"], ["bash"]), null, "gone: the default shell");
  eq(worktreeArgs("D", "b", true), ["worktree", "add", "D", "b"], "existing branch");
  eq(worktreeArgs("D", "b", false), ["worktree", "add", "-b", "b", "D"], "new branch");
  eq(parseHead("C:/p/shop\nmain\n"), { top: "C:/p/shop", branch: "main" }, "head");
  eq(parseHead(""), null, "not a repository");
  eq(parseBranches("main\r\n  fix/a\n\n"), ["main", "fix/a"], "branches");
  eq(parseOrigin("origin\norigin/HEAD\norigin/main\norigin/fix/b\nfork/x\n", ["main"]), ["fix/b"], "origin's branches not here yet");
  if (!worktreeRefusal("fatal: 'main' is already checked out at 'C:/p/shop'", "D", "main").includes("checked out in another folder")) throw new Error("checked out");
  if (!worktreeRefusal("fatal: a branch named 'x' already exists", "D", "x").includes("pick it from the list")) throw new Error("branch exists");
  if (!worktreeRefusal("fatal: 'D' already exists", "D", "x").includes("remove that folder")) throw new Error("path exists");
  if (!worktreeRefusal("boom", "D", "x").includes("boom")) throw new Error("git's words");
  eq(commandLine(["claude", "--settings", "{".repeat(40), "--model", "opus"]), "claude --settings … --model opus", "long argument elided");
  eq(commandLine(["codex", "--config", "model_reasoning_effort=high"]), "codex --config model_reasoning_effort=high", "plain");
  eq(commandLine(["x", "a b", ""]), 'x "a b" ""', "quoted");
  eq(uniqueName("shell", ["shell", "shell 2"]), "shell 3", "unique");
  eq(uniqueName("api", ["shell"]), "api", "free");
  eq(defaultName("", "C:/Users/me", "pwsh", []), "pwsh", "home: the shell's name");
  eq(defaultName("C:/Users/me/", "C:/Users/me", "shell", ["shell"]), "shell 2", "home typed");
  eq(defaultName("C:\\code\\payments", "C:/Users/me", "shell", ["payments"]), "payments 2", "the directory's last part");
  eq(needsRestart({ dir: "C:/a" }, { dir: "C:\\a\\" }), false, "same directory");
  eq(needsRestart({ dir: "C:/a", run: "claude" }, { dir: "C:/a" }), true, "an agent no more");
  eq(needsRestart({ branch: "main" }, { branch: "main", shell: undefined }), false, "nothing that runs changed");
  eq(resumeArgs(["--resume", "{session}"], "abc"), ["--resume", "abc"], "resume");
  eq(resumeArgs(["--resume", "{session}"], undefined), [], "no session");
}
