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

/** Asked in a worktree: the main repository's `.git`, absolute. Its parent is where `worktree remove` runs. */
export const COMMON_DIR = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
/** `COMMON_DIR`'s answer as the repository's top folder; null when it is no `<top>/.git` (a bare repository, nothing). */
export function repoTopOf(out: string): string | null {
  const d = out.trim().replace(/[\\/]+$/, "");
  const m = /^(.+)[\\/]\.git$/.exec(d);
  return m ? m[1] : null;
}
/** Asked in a worktree before Delete offers to remove it: what is not committed, what git ignores (a folder it ignores
 *  whole is one line, never walked) and whether it is on a branch. Every option is said: a setting of the person's
 *  (`status.showUntrackedFiles`) hides nothing. */
export const STATUS = ["status", "--porcelain=v1", "-z", "--branch", "--untracked-files=all", "--ignored=matching", "--ignore-submodules=none"];
/** A line when it has submodules: git removes no worktree that does. */
export const SUBMODULES = ["ls-files", "--", ".gitmodules"];
/** How many commits of a detached worktree are on no branch, remote or tag: git would drop them without a word. */
export const LOOSE = ["rev-list", "--count", "HEAD", "--not", "--branches", "--remotes", "--tags"];
/** Asked in the repository's top folder: how many commits of `branch` are not in what is checked out there, what
 *  `git branch -d` goes by. No main branch is guessed, and one that only another branch or a remote has counts too. */
export const unmergedOf = (branch: string): string[] => ["rev-list", "--count", `refs/heads/${branch}`, "--not", "HEAD"];
/** `unmergedOf` failed because the branch is not there; any other failure (nothing checked out yet) is git's to say. */
export const branchGone = (err: string, branch: string): boolean => /unknown revision|bad revision/.test(err) && err.includes(`'refs/heads/${branch}'`);

/** `STATUS`' answer: files not committed, files and folders ignored (`sample`, one of them, a file first), and a detached HEAD. */
export function parseStatus(out: string): { dirty: number; files: number; folders: number; sample: string; detached: boolean } {
  const got = { dirty: 0, files: 0, folders: 0, sample: "", detached: false };
  const lines = out.split("\0");
  for (let i = 0; i < lines.length; i++) {
    const [xy, path] = [lines[i].slice(0, 2), lines[i].slice(3)];
    if (!xy) continue;
    if (xy === "##") got.detached = path === "HEAD (no branch)";
    else if (xy === "!!") {
      const folder = path.endsWith("/");
      if (!got.sample || (!folder && !got.files)) got.sample = path;
      got[folder ? "folders" : "files"]++;
    } else {
      got.dirty++;
      // With `-z` a rename or a copy names the old path in a field of its own.
      if (/[RC]/.test(xy)) i++;
    }
  }
  return got;
}

/** What Delete saw in a session's worktree (`lookAt`): what keeps it, and what would go with it. */
export interface Look {
  /** Files not committed, commits on no branch, and the other sessions in it. */
  dirty: number;
  loose: number;
  shared: number;
  submodule: boolean;
  /** Files git was told not to look at: `dirty` cannot count their changes. */
  unseen: number;
  /** What the host found in it that must not go with it, in its words, and whether it could look through all of it. */
  holds: string | null;
  whole: boolean;
  /** What git ignores there, which it deletes without a word. */
  files: number;
  folders: number;
  sample: string;
  /** The list was cut: there are more files than were counted. `sum` changes with any name in the whole of it. */
  more: boolean;
  sum: string;
  /** Its branch's commits git calls not merged; null when the branch is not there. */
  unmerged: number | null;
  /** Why it stays, a sentence of its own, when nothing of the above could be read or matters. */
  stays?: string;
}
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
/** Delete's question for a worktree: the line under its text, the tick it offers (none: the worktree stays), and
 *  whether the branch goes too: only when git calls it merged. */
export function worktreeWords(look: Look, branch: string): { line?: string; tick?: string; dropBranch: boolean } {
  if (look.stays) return { line: look.stays, dropBranch: false };
  const more = look.more ? "more than " : "";
  const keeps = [
    look.dirty && `${more}${count(look.dirty, "file")} ${look.dirty === 1 ? "is" : "are"} not committed`,
    look.unseen && `${count(look.unseen, "file")} ${look.unseen === 1 ? "is" : "are"} marked so that git does not look at ${look.unseen === 1 ? "it" : "them"} (skip-worktree or assume-unchanged)`,
    look.loose && `${count(look.loose, "commit")} in it ${look.loose === 1 ? "is" : "are"} on no branch`,
    look.submodule && "it has a submodule, and git does not remove those",
    look.holds,
    !look.whole && "it holds too many files to look through",
    look.shared && `${count(look.shared, "other session")} ${look.shared === 1 ? "works" : "work"} in it`,
  ].filter(Boolean);
  if (keeps.length) return { line: `Its worktree stays: ${keeps.join("; ")}.`, dropBranch: false };
  const ignored = [look.files && count(look.files, "file"), look.folders && count(look.folders, "folder")].filter(Boolean);
  const lines = [
    ignored.length && `${more}${ignored.join(" and ")} that git ignores, such as ${look.sample}, ${look.files + look.folders === 1 ? "goes" : "go"} with its worktree for good.`,
    look.unmerged === null && `Branch ${branch} is not there any more.`,
    look.unmerged && `${count(look.unmerged, "commit")} of branch ${branch} ${look.unmerged === 1 ? "is" : "are"} not merged, so the branch stays.`,
  ].filter(Boolean);
  const dropBranch = look.unmerged === 0;
  return { ...(lines.length ? { line: lines.join(" ") } : {}), tick: `Also remove its worktree${dropBranch ? ` and branch ${branch}` : ""}`, dropBranch };
}

/**
 * What deleting a worktree session with "also remove its worktree" runs (audit A18), in the repository's top folder,
 * in order. Never forced: git refuses a worktree with changes and a branch not merged.
 */
export function dropWorktreeArgs(dir: string, branch: string | undefined): string[][] {
  return [["worktree", "remove", dir], ...(branch ? [["branch", "-d", branch]] : [])];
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

/** Why git did not add a worktree, read from its words: the branch is checked out elsewhere, the new branch or the folder exists, the name is no branch, or anything else. */
export type WorktreeFault = "checked-out" | "branch-exists" | "folder-exists" | "no-branch" | "other";
export function worktreeFault(err: string): WorktreeFault {
  const e = err.toLowerCase();
  if (/already checked out|is already used by worktree|already used by worktree/.test(e)) return "checked-out";
  if (e.includes("already exists")) return e.includes("branch") ? "branch-exists" : "folder-exists";
  return e.includes("invalid reference") || e.includes("not a valid branch name") ? "no-branch" : "other";
}
/** git's refusal to add a worktree, said with what to do; git's own words when it is none of these. */
export function worktreeRefusal(err: string, dir: string, branch: string): string {
  const said: Record<WorktreeFault, string> = {
    "checked-out": `${branch} is checked out in another folder already: pick another branch, type a new one, or turn New worktree off and open that folder.`,
    "branch-exists": `A branch named ${branch} exists already: pick it from the list instead of typing it.`,
    "folder-exists": `${dir} exists already: remove that folder, or pick another branch.`,
    "no-branch": `git does not take ${branch} as a branch: pick one from the list, or type another name.`,
    other: `git could not add the worktree: ${err.trim() || "no reason given"}. Fix that, then Start again.`,
  };
  return said[worktreeFault(err)];
}

// ── What `orrery.session.create` checks of its input (the rest is `session-acts.ts`'s) ──────────────────────────────
/** A refusal as a caller gets it: why, and what to do next. */
type Refused = { why: string; fix: string };

/**
 * `agent` must be a launcher found on this computer, by its id. Anything else is refused with the ids that are: a
 * `[[shells]]` name too, since a shell's command can be written by a repository's own file. Null: it is one.
 */
export function agentProblem(agent: string, found: string[]): Refused | null {
  if (found.includes(agent)) return null;
  return { why: agent ? `${agent} is no agent installed here` : "no agent was passed", fix: found.length ? `pass one of: ${found.join(", ")}` : "ask the person to install an agent in Add-ons" };
}

/**
 * A model or an effort a caller passes must be one its launcher lists (`listed`): only a listed value ever reaches the
 * command line. Null: it is, or none was passed.
 */
export function pickProblem(title: string, what: "model" | "effort", value: string, listed: string[]): Refused | null {
  if (!value || listed.includes(value)) return null;
  return listed.length ? { why: `${title} has no ${what} ${value}`, fix: `pass one of: ${listed.join(", ")}` } : { why: `${title} takes no ${what} here`, fix: "leave it out" };
}

/**
 * `worktree`, a branch's name, against the directory's repository (`repo` null: it is none): the name is always checked;
 * a branch that is here or on origin is checked out in the new worktree, another is made from what is checked out.
 */
export function worktreePlan(worktree: string, repo: { branches: string[]; origin: string[] } | null): { branch: string; making: boolean } | { refused: Refused } {
  const branch = worktree.trim();
  const problem = branchProblem(branch);
  if (problem) return { refused: { why: `worktree is no branch name: ${problem.replace(/\.$/, "")}`, fix: "pass another branch name" } };
  if (!repo) return { refused: { why: "that folder is no repository, so no worktree", fix: "leave worktree out" } };
  return { branch, making: !repo.branches.includes(branch) && !repo.origin.includes(branch) };
}

/** What will run, for the footer: an argument with spaces quoted, one over 32 characters (Claude Code's hooks) as `…`. */
export function commandLine(parts: string[]): string {
  return parts.map((a) => (a.length > 32 ? "…" : /\s/.test(a) || !a ? `"${a}"` : a)).join(" ");
}

/** The system's shells, tried in order until one is on PATH. Elsewhere `sh` starts `$SHELL`. */
export function systemShells(windows: boolean): [string, string[]][] {
  return windows ? [["pwsh", ["-NoLogo"]], ["powershell", ["-NoLogo"]], ["cmd", []]] : [["sh", ["-c", 'exec "${SHELL:-bash}"']]];
}

/** The most characters of a session's name (`nameProblem`, and the node's own check). */
export const NAME_MAX = 80;
/** `base`, else `base 2`, `base 3`… : the first not in `taken`. A long `base` is cut so that the number fits `NAME_MAX`. */
export function uniqueName(base: string, taken: string[]): string {
  if (!taken.includes(base)) return base;
  const numbered = (n: number) => `${[...base].slice(0, NAME_MAX - ` ${n}`.length).join("").trimEnd()} ${n}`;
  let n = 2;
  while (taken.includes(numbered(n))) n++;
  return numbered(n);
}

/** A new session's name when none is typed: the directory's last part, or `fallback` (the shell's or agent's) at home. */
export function defaultName(dir: string, home: string, fallback: string, taken: string[]): string {
  const d = dir.trim().replace(/[\\/]+$/, "");
  const last = d && d !== home.replace(/[\\/]+$/, "") ? d.slice(Math.max(d.lastIndexOf("/"), d.lastIndexOf("\\")) + 1) : "";
  return uniqueName(last || fallback, taken);
}

// ── Accounts of one agent, side by side: each is a folder of its own ────────────────────────────────────────────────
/** A row of the person's accounts, as the host answers it. No `folder`: the usual account's name. `why`: what is wrong with a row written by hand; no session starts on it. */
export interface Account {
  agent: string;
  name: string;
  folder?: string | null;
  /** Where its key comes from, as in the file: `$NAME` of a variable, or a command's words. Null: written wrong. */
  key?: string | string[] | null;
  why?: string;
}
/** Where an account's key comes from, in words: a command by its program alone, as an argument can be private. `""`: it has none. */
export const keyFrom = (key: string | string[] | null | undefined): string => {
  const source = Array.isArray(key) ? key[0]?.split(/[\\/]/).pop() : key;
  return source ? `key from ${source}` : "";
};
/** The accounts `agent` has beside the usual one. None: nothing of accounts is drawn, asked or sent. */
export const addedAccounts = (rows: Account[], agent: string): Account[] => rows.filter((a) => a.agent === agent && a.folder && !a.why);
/** The name the person gave the usual account; undefined: none. */
export const usualName = (rows: Account[], agent: string): string | undefined => rows.find((a) => a.agent === agent && !a.folder && !a.why)?.name;
/** An account in words: `""` is the usual one. */
export const accountName = (rows: Account[], agent: string, account: string | undefined): string => account || (usualName(rows, agent) ?? "Usual");
/** What a session of `agent` says of its account: `""` while that agent has one account only. */
export const accountTag = (rows: Account[], agent: string, account: string | undefined): string => (account || addedAccounts(rows, agent).length ? accountName(rows, agent, account) : "");
/** Why the usual account's folder may not be the person's own; null: it is theirs. `account`: a launcher's (`unsure`). */
export const accountUnsure = (account: { usual: string; unsure?: string } | null | undefined): string | null =>
  account?.unsure ? `This is ${account.usual}. Orrery was opened from a session on another account and cannot see a ${account.unsure} of your own: if you set one, open Orrery from outside its sessions.` : null;
/** The folder proposed for an account named `name`: beside the usual one, never in it. */
export function accountFolder(usual: string, name: string): string {
  if (!name.trim()) return "";
  return `${usual.replace(/[\\/]+$/, "")}-${name.trim().toLowerCase().replace(/[^a-z0-9._-]+/g, "-").replace(/^[-.]+|[-.]+$/g, "") || "account"}`;
}
/** What the usual account reads as without a name of its own: an added one never takes it. */
export const isUsual = (name: string): boolean => name.trim().toLowerCase() === "usual";
/** Why nothing can start on `account` of `agent` ("": the usual one); null: it can. `knows`: its launcher has accounts. */
export function accountProblem(rows: Account[], agent: string, title: string, knows: boolean, account: string): string | null {
  if (!account || account === usualName(rows, agent)) return null;
  if (!knows) return `${title}'s extension does not know accounts`;
  const row = rows.find((a) => a.agent === agent && a.name === account);
  return !row ? `${title} has no account ${account} in config-ade.toml` : row.why ? `The account ${account} of ${title} does not hold: ${row.why.replace(/\.$/, "")}` : null;
}
/** The names a caller can pass. */
export const accountNames = (rows: Account[], agent: string): string => [accountName(rows, agent, ""), ...addedAccounts(rows, agent).map((a) => a.name)].join(", ");
/** The account a caller names, as a session keeps it (`""`: the usual one), or a refusal with the names there are. */
export function accountPick(rows: Account[], agent: string, title: string, name: string): { account: string } | { refused: Refused } {
  const added = addedAccounts(rows, agent);
  if (added.some((a) => a.name === name)) return { account: name };
  if (added.length && name === accountName(rows, agent, "")) return { account: "" };
  return added.length
    ? { refused: { why: accountProblem(rows, agent, title, true, name) ?? `${title} has no account ${name}`, fix: `pass one of: ${accountNames(rows, agent)}; or leave account out` } }
    : { refused: { why: `${title} has one account here`, fix: "leave account out" } };
}
/** Said once for each account: what of the person's environment its agent does not get. */
export const withoutLine = (session: string, account: string, names: string[]): string =>
  `${session} runs on ${account}, without ${names.join(", ")} from your environment: ${names.length === 1 ? "that key would have paid" : "those would have been used"} instead.`;

/** What a running session's terminal must restart for: a new directory, branch, shell, program or account. */
export interface Runs {
  dir?: string;
  branch?: string;
  shell?: string;
  run?: string;
  account?: string;
}
export function needsRestart(was: Runs, now: Runs): boolean {
  const same = (a?: string, b?: string) => (a ?? "").replace(/\\/g, "/").replace(/\/+$/, "") === (b ?? "").replace(/\\/g, "/").replace(/\/+$/, "");
  return !same(was.dir, now.dir) || !same(was.branch, now.branch) || !same(was.shell, now.shell) || !same(was.run, now.run) || (was.account ?? "") !== (now.account ?? "");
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
/** Stop asks first while the agent works or waits for you (a permission, a question): both end what it was doing. */
export const asksBeforeStop = (run: Run) => run === "working" || run === "needs-you";
/** Weakest first. `done`, `exited`, `away` and `idle` come from a mark (`markOf` in bits.tsx), never from `runOf`. */
const RANK = ["stopped", "exited", "away", "idle", "running", "done", "working", "needs-you"];
/**
 * A folder's state: its sessions' strongest (needs you > working > done > running > idle > exited > stopped). Given
 * `stateOf`'s states it answers one of them; given marks, done and exited come through for the folder's mark (UX A7).
 */
export function strongest<T extends string>(runs: T[]): T | "stopped" {
  return runs.reduce<T | "stopped">((a, b) => (RANK.indexOf(b) > RANK.indexOf(a) ? b : a), "stopped");
}
/** What Continue adds: `resume` with the CLI's session id when the session has one, else the launcher's `continue`. */
export function continueArgs(cont: string[] | undefined, resume: string[] | undefined, session: string | undefined): string[] {
  const r = resumeArgs(resume, session);
  return r.length ? r : (cont ?? []);
}
