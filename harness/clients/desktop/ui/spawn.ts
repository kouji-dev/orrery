// New agent's git logic, with no drawing and no imports (node runs it as it is, `spawn.test.ts`): a branch name's
// check, the new worktree's folder, the git argv the host runs, and git's refusals in words that say what to do.

/** What `git branch --list`, `rev-parse` and `worktree add` may be asked through the host (`orrery.git`). */
export const BRANCHES = ["branch", "--list", "--format=%(refname:short)"];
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

/** The new worktree's folder: `<repo>/../<repo>-worktrees/<branch>`, beside the repository, never inside it. */
export function worktreeDir(top: string, branch: string): string {
  const t = top.replace(/[\\/]+$/, "");
  const sep = t.includes("\\") && !t.includes("/") ? "\\" : "/";
  const at = Math.max(t.lastIndexOf("/"), t.lastIndexOf("\\"));
  const parent = at > 0 ? t.slice(0, at) : t;
  const name = t.slice(at + 1) || "repo";
  return [parent, `${name}-worktrees`, slug(branch)].join(sep);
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
  eq(worktreeArgs("D", "b", true), ["worktree", "add", "D", "b"], "existing branch");
  eq(worktreeArgs("D", "b", false), ["worktree", "add", "-b", "b", "D"], "new branch");
  eq(parseHead("C:/p/shop\nmain\n"), { top: "C:/p/shop", branch: "main" }, "head");
  eq(parseHead(""), null, "not a repository");
  eq(parseBranches("main\r\n  fix/a\n\n"), ["main", "fix/a"], "branches");
  if (!worktreeRefusal("fatal: 'main' is already checked out at 'C:/p/shop'", "D", "main").includes("checked out in another folder")) throw new Error("checked out");
  if (!worktreeRefusal("fatal: a branch named 'x' already exists", "D", "x").includes("pick it from the list")) throw new Error("branch exists");
  if (!worktreeRefusal("fatal: 'D' already exists", "D", "x").includes("remove that folder")) throw new Error("path exists");
  if (!worktreeRefusal("boom", "D", "x").includes("boom")) throw new Error("git's words");
  eq(commandLine(["claude", "--settings", "{".repeat(40), "--model", "opus"]), "claude --settings … --model opus", "long argument elided");
  eq(commandLine(["codex", "--config", "model_reasoning_effort=high"]), "codex --config model_reasoning_effort=high", "plain");
  eq(commandLine(["x", "a b", ""]), 'x "a b" ""', "quoted");
}
