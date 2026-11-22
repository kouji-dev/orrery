// What the Pull requests view knows, apart from drawing: read `gh pr list` and `gh pr view` as JSON, sum up each
// pull request's checks in a word and a glyph, and say what to do when gh is missing, signed out or refused.

import { exec, type ExecResult, type Result } from "@getorrery/app";

const CHECKS = "statusCheckRollup";
export const LIST_ARGS = ["pr", "list", "--json", `number,title,headRefName,author,isDraft,reviewDecision,${CHECKS}`, "-L", "30"];
export const viewArgs = (n: number) => [
  "pr",
  "view",
  String(n),
  "--json",
  `number,title,body,state,headRefName,baseRefName,author,url,isDraft,reviewDecision,additions,deletions,${CHECKS}`,
];

export type CheckState = "pass" | "fail" | "pending" | "skipped";
export interface Check {
  name: string;
  state: CheckState;
}

export interface Pr {
  number: number;
  title: string;
  branch: string;
  author: string;
  draft: boolean;
  /** `approved`, `changes requested`, `review required`, or empty. */
  review: string;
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
  const s = String(c.conclusion || c.state || c.status || "").toUpperCase();
  if (s === "SUCCESS") return { name, state: "pass" };
  if (["FAILURE", "ERROR", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE"].includes(s)) return { name, state: "fail" };
  if (["SKIPPED", "NEUTRAL", "STALE"].includes(s)) return { name, state: "skipped" };
  return { name, state: "pending" };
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

export async function loadList(cwd: string): Promise<List> {
  const r = await exec("gh", LIST_ARGS, { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return parseList(r.value.stdout);
}

export async function loadDetail(cwd: string, n: number): Promise<Detail> {
  const r = await exec("gh", viewArgs(n), { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return parseDetail(r.value.stdout);
}
