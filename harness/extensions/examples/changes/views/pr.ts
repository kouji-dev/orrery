// Create pull request, from the Changes dialog: what it reads (gh signed in, the branch, origin's default branch and
// the others, pushed or not, a pull request open for it already), the title and body drafted from the commits, the
// push asked first, and `gh pr create`. The same reads and gh calls as the Pull requests view's (`prs.ts`,
// `compose.ts` there). shortcut: copied, since a view bundles only its own folder; move both into @getorrery/app
// when a third view needs them.

import { exec, notify, type ExecResult, type Result } from "@getorrery/app";
import { signal } from "@getorrery/app/ui";
import { failure, push, QUIET } from "./changes";

export type Problem = { why: string; fix: string };
export interface Commit {
  subject: string;
  body: string;
}
/** A pull request on GitHub: its number and its page. */
export interface Opened {
  number: number;
  url: string;
}
export interface PrInfo {
  branch: string;
  /** The base proposed: origin's default branch. */
  base: string;
  /** origin's branches, the head left out. */
  bases: string[];
  /** The branch tracks a remote branch. */
  upstream: boolean;
  /** Commits not pushed yet (0 without an upstream). */
  unpushed: number;
  /** A pull request open for this branch already. */
  existing?: Opened;
}
export type Prepared = ({ ok: true } & PrInfo) | ({ ok: false } & Problem);

const INSTALL = "Install the GitHub CLI from https://cli.github.com, then run `gh auth login` in a terminal and try again.";

/** gh's failure in words, with what to do. */
export function ghProblem(r: Result<ExecResult>): Problem {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    if (/not found|no such file|cannot find|not recognized|ENOENT/i.test(r.error)) return { why: "The GitHub CLI (gh) is not installed on this machine.", fix: INSTALL };
    return { why: r.error, fix: "Check that the machine is connected, then try again." };
  }
  const stderr = r.value.stderr.trim();
  if (/gh auth login|not logged in|authentication/i.test(stderr)) return { why: "gh is not signed in to GitHub.", fix: "Run `gh auth login` in a terminal, then try again." };
  if (/no git remotes|could not determine|none of the git remotes/i.test(stderr)) return { why: "This folder has no GitHub repository gh can find.", fix: "Add a GitHub remote (git remote add origin <url>), then try again." };
  return { why: stderr || `gh exited with code ${r.value.code}.`, fix: "Fix what gh says, then try again." };
}

const git = (cwd: string, args: string[]) => exec("git", [QUIET, ...args], { cwd });
const ran = (r: Result<ExecResult>) => r.ok && r.value.code === 0;
const lines = (s: string) => s.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
export const numberOf = (url: string) => Number(/\/pull\/(\d+)/.exec(url)?.[1] ?? 0);

/** What Create pull request needs, or why it cannot. shortcut: the remote is `origin`; a fork's `upstream` is not offered. */
export async function preparePr(cwd: string): Promise<Prepared> {
  const auth = await exec("gh", ["auth", "status"], { cwd });
  if (!ran(auth)) return { ok: false, ...ghProblem(auth) };
  const head = await git(cwd, ["rev-parse", "--abbrev-ref", "HEAD"]);
  if (!ran(head) || !head.ok) return { ok: false, ...failure(head) };
  const branch = head.value.stdout.trim();
  if (branch === "HEAD") return { ok: false, why: "No branch is checked out (a detached HEAD).", fix: "Make a branch from the branch chip, then try again." };
  const up = await git(cwd, ["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]);
  const upstream = ran(up);
  const count = upstream ? await git(cwd, ["rev-list", "--count", "@{u}..HEAD"]) : undefined;
  const unpushed = count?.ok && count.value.code === 0 ? Number(count.value.stdout.trim()) || 0 : 0;
  const def = await git(cwd, ["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]);
  const remote = await git(cwd, ["branch", "-r", "--format=%(refname:short)"]);
  const bases = remote.ok && remote.value.code === 0 ? lines(remote.value.stdout).filter((b) => b.startsWith("origin/") && b !== "origin/HEAD").map((b) => b.slice(7)).filter((b) => b !== branch) : [];
  const fromDef = def.ok && def.value.code === 0 ? def.value.stdout.trim().replace(/^origin\//, "") : "";
  const base = fromDef || (bases.includes("main") ? "main" : bases.includes("master") ? "master" : (bases[0] ?? "main"));
  const info: PrInfo = { branch, base, bases: bases.includes(base) ? bases : [base, ...bases], upstream, unpushed };
  // gh finds a branch's pull request only once the branch is on GitHub.
  if (upstream) {
    const v = await exec("gh", ["pr", "view", branch, "--json", "number,url,state"], { cwd });
    if (ran(v) && v.ok) {
      try {
        const o = JSON.parse(v.value.stdout) as { number?: number; url?: string; state?: string };
        if (String(o.state).toUpperCase() === "OPEN" && o.url) info.existing = { number: Number(o.number), url: o.url };
      } catch {
        // Not JSON: treated as none; Create says gh's words if it refuses.
      }
    }
  }
  return { ok: true, ...info };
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

/** The commits on the branch that `origin/<base>` does not have, newest first. */
export async function commitsAhead(cwd: string, base: string): Promise<{ ok: true; commits: Commit[] } | ({ ok: false } & Problem)> {
  const r = await git(cwd, ["log", "--format=%s%x1f%b%x1e", `origin/${base}..HEAD`]);
  if (!ran(r) || !r.ok) return { ok: false, why: failure(r).why.replace(/^fatal: /, ""), fix: `Fetch it (git fetch origin ${base}), or pick another base.` };
  return { ok: true, commits: parseLog(r.value.stdout) };
}

/** As `gh pr create --fill`: one commit gives its subject and body; more give the branch's name and their subjects, oldest first. */
export function draftFrom(branch: string, commits: Commit[]): { title: string; body: string } {
  if (commits.length === 1) return { title: commits[0].subject, body: commits[0].body };
  const name = (branch.split("/").pop() ?? branch).replace(/[-_]+/g, " ").trim();
  return { title: name.charAt(0).toUpperCase() + name.slice(1), body: [...commits].reverse().map((c) => `- ${c.subject}`).join("\n") };
}

export const nothingAhead = (branch: string, base: string): Problem => ({ why: `${branch} has no commits that ${base} does not have.`, fix: "Commit on the branch first, or pick another base." });

export interface NewPr {
  branch: string;
  base: string;
  title: string;
  body: string;
  draft: boolean;
  ahead: number;
}

/** `gh pr create`, the head named so gh never asks where to push; answers the new pull request. */
export async function createPr(cwd: string, pr: NewPr): Promise<({ ok: true } & Opened) | ({ ok: false } & Problem)> {
  if (!pr.title.trim()) return { ok: false, why: "A pull request needs a title.", fix: "Type one, then create it." };
  if (!pr.base) return { ok: false, why: "No base branch is picked.", fix: "Pick the branch to merge into." };
  if (pr.ahead === 0) return { ok: false, ...nothingAhead(pr.branch, pr.base) };
  const args = ["pr", "create", "--head", pr.branch, "--base", pr.base, "--title", pr.title.trim(), "--body", pr.body, ...(pr.draft ? ["--draft"] : [])];
  const r = await exec("gh", args, { cwd });
  if (r.ok && r.value.code === 0) {
    const url = lines(r.value.stdout).pop() ?? "";
    return { ok: true, number: numberOf(url), url };
  }
  return { ok: false, ...ghProblem(r) };
}

/** `gh pr view <n> --web`: the pull request's page in the browser of the session's machine. */
export async function openOnGitHub(cwd: string, n: number): Promise<{ ok: true } | ({ ok: false } & Problem)> {
  const r = await exec("gh", ["pr", "view", String(n), "--web"], { cwd });
  return ran(r) ? { ok: true } : { ok: false, ...ghProblem(r) };
}

export type PrForm = ReturnType<typeof prForm>;

/** The dialog's state: read, drafted, asked to push, created. Every call is the person's own press. */
export function prForm(cwd: () => string | undefined) {
  const open = signal(false);
  const info = signal<PrInfo | undefined>(undefined);
  /** Why it cannot go on (gh, sign-in, branch, base); the form stays for what can be fixed in it. */
  const problem = signal<Problem | undefined>(undefined);
  /** undefined while the commits are read. */
  const ahead = signal<Commit[] | undefined>(undefined);
  const title = signal("");
  const body = signal("");
  const base = signal("");
  const draft = signal(false);
  /** Push is asked first: the branch is not on GitHub, or has commits it does not have. */
  const asking = signal(false);
  /** What runs now, said on the button: `Reading…`, `Pushing…`, `Creating…`. */
  const busy = signal<string | undefined>(undefined);
  /** The pull request just created. */
  const created = signal<Opened | undefined>(undefined);
  let drafted = { title: "", body: "" };

  const readAhead = async (c: string, b: string) => {
    ahead.set(undefined);
    const r = await commitsAhead(c, b);
    if (!r.ok) {
      ahead.set([]);
      return problem.set(r);
    }
    ahead.set(r.commits);
    problem.set(r.commits.length ? undefined : nothingAhead(info()?.branch ?? "The branch", b));
    // Re-draft only what the person has not edited.
    const next = draftFrom(info()?.branch ?? "", r.commits);
    if (title() === drafted.title) title.set(next.title);
    if (body() === drafted.body) body.set(next.body);
    drafted = next;
  };

  const form = {
    open,
    info,
    problem,
    ahead,
    title,
    body,
    base,
    draft,
    asking,
    busy,
    created,
    /** Open the dialog and read what it needs; a branch with a pull request shows that one instead. */
    async start() {
      const c = cwd();
      if (!c) return;
      open.set(true);
      info.set(undefined);
      problem.set(undefined);
      created.set(undefined);
      ahead.set(undefined);
      asking.set(false);
      draft.set(false);
      title.set("");
      body.set("");
      drafted = { title: "", body: "" };
      busy.set("Reading…");
      const r = await preparePr(c);
      busy.set(undefined);
      if (!r.ok) return problem.set({ why: r.why, fix: r.fix });
      const { ok: _ok, ...i } = r;
      info.set(i);
      base.set(i.base);
      if (!i.existing) await readAhead(c, i.base);
    },
    close() {
      open.set(false);
      asking.set(false);
    },
    async pick(b: string) {
      const c = cwd();
      if (!c || b === base()) return;
      base.set(b);
      await readAhead(c, b);
    },
    /** Push (tracked from now on when it was not), then Create goes on. */
    async push() {
      const c = cwd();
      const i = info();
      asking.set(false);
      if (!c || !i) return;
      busy.set("Pushing…");
      const r = await push(c, i.branch, { setUpstream: !i.upstream });
      busy.set(undefined);
      if (!r.ok) return problem.set({ why: r.why, fix: r.fix });
      info.set({ ...i, upstream: true, unpushed: 0 });
      notify(`Pushed ${i.branch}.`);
      await form.create();
    },
    async create() {
      const c = cwd();
      const i = info();
      if (!c || !i || busy()) return;
      // Not on GitHub, or behind the local branch: ask to push first; Push goes on to Create.
      if (!i.upstream || i.unpushed > 0) return asking.set(true);
      busy.set("Creating…");
      const r = await createPr(c, { branch: i.branch, base: base(), title: title(), body: body(), draft: draft(), ahead: ahead()?.length ?? 0 });
      busy.set(undefined);
      if (!r.ok) return problem.set({ why: r.why, fix: r.fix });
      created.set({ number: r.number, url: r.url });
      notify(`Pull request #${r.number} created.`);
    },
    /** Create can run: read, no pull request yet, commits ahead, a title. */
    ready: () => !!info() && !info()!.existing && !busy() && (ahead()?.length ?? 0) > 0 && !!title().trim(),
  };
  return form;
}
