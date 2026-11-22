// What the CI board knows, apart from drawing: read `gh run list --json`, turn each run into a line, and say
// what to do when gh is missing, signed out, or refused.

import { exec, type ExecResult, type Result } from "@getorrery/app";

export const FIELDS = "status,conclusion,name,headBranch,createdAt";
export const GH_ARGS = ["run", "list", "--json", FIELDS, "-L", "20"];

export interface Run {
  name: string;
  branch: string;
  /** One word: `success`, `failure`, `running`, `queued`, `cancelled`… */
  state: string;
  /** A glyph beside the word, so the state reads without colour. */
  glyph: string;
  createdAt: string;
}

export type Board = { ok: true; runs: Run[] } | { ok: false; why: string; fix: string };

const GLYPH: Record<string, string> = {
  success: "✓",
  failure: "✗",
  timed_out: "✗",
  startup_failure: "✗",
  action_required: "!",
  cancelled: "–",
  skipped: "–",
  neutral: "–",
  stale: "–",
  running: "●",
  queued: "○",
};

/** `status` is `completed` with a `conclusion`, or a state of its own (`in_progress`, `queued`, `waiting`…). */
function stateOf(status: string, conclusion: string): string {
  if (status === "completed") return conclusion || "completed";
  if (status === "in_progress") return "running";
  if (status === "queued" || status === "waiting" || status === "requested" || status === "pending") return "queued";
  return status;
}

/** Parse gh's JSON. Anything that is not an array of runs is an error, never a half board. */
export function parseRuns(json: string): Board {
  let raw: unknown;
  try {
    raw = JSON.parse(json);
  } catch {
    return { ok: false, why: "gh answered something that is not JSON.", fix: "Update the GitHub CLI (gh 2.x reads `--json`), then press r." };
  }
  if (!Array.isArray(raw)) return { ok: false, why: "gh answered JSON that is not a list of runs.", fix: "Update the GitHub CLI, then press r." };
  const runs = raw.map((r: Record<string, unknown>) => {
    const state = stateOf(String(r.status ?? ""), String(r.conclusion ?? ""));
    return {
      name: String(r.name ?? ""),
      branch: String(r.headBranch ?? ""),
      state,
      glyph: GLYPH[state] ?? "·",
      createdAt: String(r.createdAt ?? ""),
    };
  });
  return { ok: true, runs };
}

/** `3m`, `2h`, `5d` since `iso`; empty when it does not parse. */
export function age(iso: string, now: number): string {
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return "";
  const s = Math.max(0, Math.round((now - t) / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86400)}d`;
}

const INSTALL = "Install the GitHub CLI from https://cli.github.com, then run `gh auth login` and press r.";

/** What to show when gh did not run, or ran and failed. */
export function failure(r: Result<ExecResult>): { why: string; fix: string } {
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
  if (/not a git repository|no git remotes|could not determine/i.test(stderr)) {
    return { why: "This folder has no GitHub repository gh can find.", fix: "Open an agent in a clone of a GitHub repository, then press r." };
  }
  return { why: stderr || `gh exited with code ${r.value.code}.`, fix: "Fix what gh says, then press r." };
}

/** The last 20 runs of the repository in `cwd`. */
export async function loadRuns(cwd: string | undefined): Promise<Board> {
  const r = await exec("gh", GH_ARGS, cwd ? { cwd } : {});
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return parseRuns(r.value.stdout);
}
