// What the Pull requests view knows, apart from drawing: read `gh pr list` and `gh pr view` as JSON, sum up each
// pull request's checks in a word and a glyph, and say what to do when gh is missing, signed out or refused.

import { agents, exec, openUrl, run, type Agent, type ExecResult, type Result } from "@getorrery/app";

const CHECKS = "statusCheckRollup";
export const LIST_ARGS = ["pr", "list", "--json", `number,title,headRefName,author,isDraft,reviewDecision,reviewRequests,${CHECKS}`, "-L", "30"];
export const viewArgs = (n: number) => [
  "pr",
  "view",
  String(n),
  "--json",
  `number,title,body,state,headRefName,baseRefName,author,url,isDraft,reviewDecision,reviewRequests,additions,deletions,${CHECKS}`,
];

export type CheckState = "pass" | "fail" | "pending" | "skipped";
export interface Check {
  name: string;
  state: CheckState;
  /** The check's page on GitHub or the CI, when it has one. */
  url?: string;
}

export interface Pr {
  number: number;
  title: string;
  branch: string;
  author: string;
  draft: boolean;
  /** `approved`, `changes requested`, `review required`, or empty. */
  review: string;
  /** Who is asked to review: a person's login, or a team's name. */
  reviewers: string[];
  checks: Check[];
}

export interface PrDetail extends Pr {
  body: string;
  state: string;
  base: string;
  url: string;
  added: number;
  deleted: number;
}

export type Problem = { why: string; fix: string };
export type List = { ok: true; prs: Pr[] } | ({ ok: false } & Problem);
export type Detail = { ok: true; pr: PrDetail } | ({ ok: false } & Problem);

export const GLYPH: Record<CheckState, string> = { pass: "✓", fail: "✗", pending: "●", skipped: "–" };

/** A CheckRun has `status` and `conclusion`; a commit status (StatusContext) has `state`. */
function checkOf(c: Record<string, unknown>): Check {
  const name = String(c.name ?? c.context ?? "check");
  const url = String(c.detailsUrl || c.targetUrl || "");
  const s = String(c.conclusion || c.state || c.status || "").toUpperCase();
  const state: CheckState =
    s === "SUCCESS"
      ? "pass"
      : ["FAILURE", "ERROR", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE"].includes(s)
        ? "fail"
        : ["SKIPPED", "NEUTRAL", "STALE"].includes(s)
          ? "skipped"
          : "pending";
  return url ? { name, state, url } : { name, state };
}

/** The checks in one phrase: `✗ 1 failing`, `● 2 running`, `✓ 5 passed`, `no checks`. */
export function checksText(checks: Check[]): string {
  const n = (s: CheckState) => checks.filter((c) => c.state === s).length;
  if (n("fail")) return `✗ ${n("fail")} failing`;
  if (n("pending")) return `● ${n("pending")} running`;
  if (n("pass")) return `✓ ${n("pass")} passed`;
  return checks.length ? "– skipped" : "no checks";
}

function prOf(r: Record<string, any>): Pr {
  return {
    number: Number(r.number),
    title: String(r.title ?? ""),
    branch: String(r.headRefName ?? ""),
    author: String(r.author?.login ?? ""),
    draft: !!r.isDraft,
    review: String(r.reviewDecision ?? "").toLowerCase().replace(/_/g, " "),
    reviewers: Array.isArray(r.reviewRequests) ? r.reviewRequests.map((q: Record<string, any>) => String(q.login ?? q.name ?? q.slug ?? "")).filter(Boolean) : [],
    checks: Array.isArray(r[CHECKS]) ? r[CHECKS].map(checkOf) : [],
  };
}

function json(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}
const NOT_JSON: Problem = { why: "gh answered something that is not the JSON asked for.", fix: "Update the GitHub CLI (gh 2.x), then press r." };

export function parseList(text: string): List {
  const raw = json(text);
  return Array.isArray(raw) ? { ok: true, prs: raw.map(prOf) } : { ok: false, ...NOT_JSON };
}

export function parseDetail(text: string): Detail {
  const r = json(text) as Record<string, any> | undefined;
  if (!r || typeof r !== "object" || Array.isArray(r)) return { ok: false, ...NOT_JSON };
  return {
    ok: true,
    pr: {
      ...prOf(r),
      body: String(r.body ?? ""),
      state: String(r.state ?? "").toLowerCase(),
      base: String(r.baseRefName ?? ""),
      url: String(r.url ?? ""),
      added: Number(r.additions ?? 0),
      deleted: Number(r.deletions ?? 0),
    },
  };
}

const INSTALL = "Install the GitHub CLI from https://cli.github.com, then run `gh auth login` and press r.";

export function failure(r: Result<ExecResult>): Problem {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    if (/not found|no such file|cannot find|not recognized|ENOENT/i.test(r.error)) {
      return { why: "The GitHub CLI (gh) is not installed on this machine.", fix: INSTALL };
    }
    return { why: r.error, fix: "Check that the machine is connected, then press r." };
  }
  const stderr = r.value.stderr.trim();
  if (/gh auth login|not logged in|authentication/i.test(stderr)) {
    return { why: "gh is not signed in to GitHub.", fix: "Run `gh auth login` in a terminal, then press r." };
  }
  if (/not a git repository|no git remotes|could not determine|none of the git remotes/i.test(stderr)) {
    return { why: "This folder has no GitHub repository gh can find.", fix: "Open an agent in a clone of a GitHub repository, then press r." };
  }
  return { why: stderr || `gh exited with code ${r.value.code}.`, fix: "Fix what gh says, then press r." };
}

export type Filter = "mine" | "review" | "all";
export const FILTERS: Filter[] = ["all", "mine", "review"];
export const FILTER_LABEL: Record<Filter, string> = { all: "All", mine: "Mine", review: "Review requested" };
export const listArgs = (f: Filter): string[] =>
  f === "mine" ? [...LIST_ARGS, "--author", "@me"] : f === "review" ? [...LIST_ARGS, "--search", "review-requested:@me"] : LIST_ARGS;

export async function loadList(cwd: string, filter: Filter = "all"): Promise<List> {
  const r = await exec("gh", listArgs(filter), { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return parseList(r.value.stdout);
}

export async function loadDetail(cwd: string, n: number): Promise<Detail> {
  const r = await exec("gh", viewArgs(n), { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return parseDetail(r.value.stdout);
}

/** How often checks still running are read again, while the view is shown: GitHub sends no event this side can hear. */
export const CHECK_POLL_MS = 30_000;

/** Some check of these pull requests (or of the one opened) is still running. */
export const pending = (prs: Pick<Pr, "checks">[]): boolean => prs.some((p) => p.checks.some((c) => c.state === "pending"));

/**
 * A check's page: in a web page beside the session (the Browser extension's `browser.open-page`), else in the
 * person's browser, else its address on the clipboard. Answers where it went.
 */
export async function openCheck(url: string): Promise<"page" | "browser" | "copied" | Problem> {
  if ((await run("browser.open-page", { url })).ok) return "page";
  if ((await openUrl(url)).ok) return "browser";
  if ((await run("clipboard", [url])).ok) return "copied";
  return { why: `The check's page did not open: ${url}`, fix: "Install the Browser extension, or copy the address into your browser." };
}

// ── Acting on GitHub: open, check out, create ──────────────────────────────

export type Done = { ok: true } | ({ ok: false } & Problem);

/** git's own failure: it ran and said why, or it could not run. */
function gitProblem(r: Result<ExecResult>, fix: string): Problem {
  if (!r.ok) return "refused" in r ? r.refused : { why: r.error, fix: "Check that the machine is connected, then try again." };
  const stderr = r.value.stderr.trim().replace(/^(fatal|error): /, "");
  if (/not a git repository/i.test(stderr)) return { why: "This folder is not a git repository.", fix: "Open an agent in a clone of a GitHub repository." };
  return { why: stderr || `git exited with code ${r.value.code}.`, fix };
}

/** `gh pr view <n> --web`: GitHub's page in the browser of the agent's machine. */
export async function openOnGitHub(cwd: string, n: number): Promise<Done> {
  const r = await exec("gh", ["pr", "view", String(n), "--web"], { cwd });
  return r.ok && r.value.code === 0 ? { ok: true } : { ok: false, ...failure(r) };
}

export const DIRTY_ARGS = ["--no-optional-locks", "status", "--porcelain"];

/** `gh pr checkout <n>` in the agent's folder; refused while it has changes not committed, so none is carried over. */
export async function checkoutPr(cwd: string, n: number): Promise<Done> {
  const st = await exec("git", DIRTY_ARGS, { cwd });
  if (!st.ok || st.value.code !== 0) return { ok: false, ...gitProblem(st, "Fix what git says, then check out again.") };
  if (st.value.stdout.trim()) return { ok: false, why: "This folder has changes that are not committed.", fix: "Commit them, or stash them (git stash), then check out again." };
  const r = await exec("gh", ["pr", "checkout", String(n)], { cwd });
  return r.ok && r.value.code === 0 ? { ok: true } : { ok: false, ...failure(r) };
}

/** The agents open in `cwd` and not stopped: who sees its files change when a branch is checked out there. */
export function agentsIn(cwd: string, list: readonly Agent[] = agents()): Agent[] {
  const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
  return list.filter((a) => a.state !== "exited" && norm(a.cwd) === norm(cwd));
}

/** A pull request's worktree folder: beside the main one, named after it and the branch (`shop-fix-login`), as the Worktrees view names its own. */
export function worktreePath(main: string, branch: string): string {
  const i = Math.max(main.lastIndexOf("/"), main.lastIndexOf("\\"));
  const sep = main[i] ?? "/";
  return `${main.slice(0, i)}${sep}${main.slice(i + 1)}-${branch.replace(/[^A-Za-z0-9._-]+/g, "-")}`;
}

export type InWorktree = { ok: true; path: string; agent: boolean } | ({ ok: false } & Problem);

/**
 * Check out pull request `n` in a new worktree beside the main one, so no agent's folder changes under it: `git worktree
 * add --detach`, then `gh pr checkout <n>` inside it (gh makes the branch, a fork's too), then New agent there
 * (`agent.new <folder>`, as Worktrees does; starting it stays the person's). `agent` says whether New agent opened.
 */
export async function checkoutPrInWorktree(cwd: string, n: number, branch: string): Promise<InWorktree> {
  const l = await git(cwd, ["worktree", "list", "--porcelain"]);
  if (!l.ok || l.value.code !== 0) return { ok: false, ...gitProblem(l, "Fix what git says, then try again.") };
  const main = /^worktree (.+)$/m.exec(l.value.stdout.replace(/\r/g, ""))?.[1];
  if (!main) return { ok: false, why: "git listed no worktree for this folder.", fix: "Open a session in a clone of the repository, then try again." };
  const path = worktreePath(main, branch || `pr-${n}`);
  const add = await exec("git", ["worktree", "add", "--detach", "--", path], { cwd });
  if (!add.ok || add.value.code !== 0) return { ok: false, ...gitProblem(add, "Remove or rename that folder (or check out here instead), then try again.") };
  const co = await exec("gh", ["pr", "checkout", String(n)], { cwd: path });
  if (!co.ok || co.value.code !== 0) {
    const p = failure(co);
    return { ok: false, why: `${path} was made, but gh did not check out #${n} there: ${p.why}`, fix: `${p.fix} Then run gh pr checkout ${n} in it, or remove it in Worktrees.` };
  }
  return { ok: true, path, agent: (await run("agent.new", [path])).ok };
}

export interface Commit {
  subject: string;
  body: string;
}

export interface CreateInfo {
  /** The agent's branch: the pull request's head. */
  branch: string;
  /** The base proposed: origin's default branch. */
  base: string;
  /** origin's branches, the head left out. */
  bases: string[];
  /** The branch has an upstream: gh can find it on GitHub. */
  upstream: boolean;
}
export type Prepared = { ok: true; info: CreateInfo } | ({ ok: false } & Problem);

const git = (cwd: string, args: string[]) => exec("git", ["--no-optional-locks", ...args], { cwd });
const lines = (s: string) => s.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);

/**
 * What Create pull request needs, or why it cannot: gh present and signed in, a branch checked out, origin's
 * branches and its default. shortcut: the remote is `origin`; a fork's `upstream` remote is not offered as base.
 */
export async function prepareCreate(cwd: string): Promise<Prepared> {
  const auth = await exec("gh", ["auth", "status"], { cwd });
  if (!auth.ok || auth.value.code !== 0) return { ok: false, ...failure(auth) };
  const head = await git(cwd, ["rev-parse", "--abbrev-ref", "HEAD"]);
  if (!head.ok || head.value.code !== 0) return { ok: false, ...gitProblem(head, "Fix what git says, then try again.") };
  const branch = head.value.stdout.trim();
  if (branch === "HEAD") return { ok: false, why: "No branch is checked out (a detached HEAD).", fix: "Check out a branch, or make one (git switch -c <name>), then try again." };
  const up = await git(cwd, ["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]);
  const def = await git(cwd, ["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]);
  const remote = await git(cwd, ["branch", "-r", "--format=%(refname:short)"]);
  const bases = remote.ok && remote.value.code === 0 ? lines(remote.value.stdout).filter((b) => b.startsWith("origin/") && b !== "origin/HEAD").map((b) => b.slice(7)).filter((b) => b !== branch) : [];
  const fromDef = def.ok && def.value.code === 0 ? def.value.stdout.trim().replace(/^origin\//, "") : "";
  const base = fromDef || (bases.includes("main") ? "main" : bases.includes("master") ? "master" : (bases[0] ?? "main"));
  return { ok: true, info: { branch, base, bases: bases.includes(base) ? bases : [base, ...bases], upstream: up.ok && up.value.code === 0 } };
}

/** `git log --format=%s%x1f%b%x1e`: a subject and a body per commit, newest first. */
export function parseLog(out: string): Commit[] {
  return out
    .split("\x1e")
    .map((c) => c.trim())
    .filter(Boolean)
    .map((c) => {
      const [subject, body = ""] = c.split("\x1f");
      return { subject: subject.trim(), body: body.trim() };
    });
}

export type Ahead = { ok: true; commits: Commit[] } | ({ ok: false } & Problem);

/** The commits on the branch that `origin/<base>` does not have, newest first. */
export async function commitsAhead(cwd: string, base: string): Promise<Ahead> {
  const r = await git(cwd, ["log", "--format=%s%x1f%b%x1e", `origin/${base}..HEAD`]);
  if (!r.ok || r.value.code !== 0) return { ok: false, ...gitProblem(r, `Fetch it (git fetch origin ${base}), or pick another base.`) };
  return { ok: true, commits: parseLog(r.value.stdout) };
}

/** As `gh pr create --fill`: one commit gives its subject and body; more give the branch's name and their subjects, oldest first. */
export function draftFrom(branch: string, commits: Commit[]): { title: string; body: string } {
  if (commits.length === 1) return { title: commits[0].subject, body: commits[0].body };
  const name = (branch.split("/").pop() ?? branch).replace(/[-_]+/g, " ").trim();
  return { title: name.charAt(0).toUpperCase() + name.slice(1), body: [...commits].reverse().map((c) => `- ${c.subject}`).join("\n") };
}

/** What Create says with nothing to propose. */
export const nothingAhead = (branch: string, base: string): Problem => ({
  why: `${branch} has no commits that ${base} does not have.`,
  fix: "Commit on the branch first, or pick another base.",
});

/** `git push --set-upstream origin <branch>`: the branch on GitHub, so a pull request can name it. */
export async function pushBranch(cwd: string, branch: string): Promise<Done> {
  const r = await exec("git", ["push", "--set-upstream", "origin", branch], { cwd });
  return r.ok && r.value.code === 0 ? { ok: true } : { ok: false, ...gitProblem(r, "Fix what git says (a sign-in, a rejected push), then push again.") };
}

export interface NewPr {
  branch: string;
  base: string;
  title: string;
  body: string;
  draft: boolean;
  /** Commits ahead of the base: none is refused before gh runs. */
  ahead: number;
}
export type Created = { ok: true; url: string } | ({ ok: false } & Problem);

/** `gh pr create`, the head named so gh never asks where to push; answers the new pull request's address. */
export async function createPr(cwd: string, pr: NewPr): Promise<Created> {
  if (!pr.title.trim()) return { ok: false, why: "A pull request needs a title.", fix: "Type one, then create it." };
  if (!pr.base) return { ok: false, why: "No base branch is picked.", fix: "Pick the branch to merge into." };
  if (pr.ahead === 0) return { ok: false, ...nothingAhead(pr.branch, pr.base) };
  const args = ["pr", "create", "--head", pr.branch, "--base", pr.base, "--title", pr.title.trim(), "--body", pr.body, ...(pr.draft ? ["--draft"] : [])];
  const r = await exec("gh", args, { cwd });
  if (r.ok && r.value.code === 0) return { ok: true, url: lines(r.value.stdout).pop() ?? "" };
  if (r.ok && /already exists/i.test(r.value.stderr)) return { ok: false, why: r.value.stderr.trim(), fix: "Open it from the list (escape, then r)." };
  return { ok: false, ...failure(r) };
}
