// What the Search view knows, apart from drawing: search the agent's folder for a text with ripgrep, or with
// `git grep` when rg is missing or not allowed, and parse `path:line:text`.

import { exec, type ExecResult, type Result } from "@getorrery/app";

/** At most this many matches are kept; the rest is counted as cut. */
export const MAX = 500;

export interface Match {
  path: string;
  line: number;
  text: string;
}

export type Found =
  | { ok: true; tool: "rg" | "git grep"; matches: Match[]; capped: boolean }
  | { ok: false; why: string; fix: string };

/** The text as typed, ignoring case. `.` as the path so rg never reads its stdin. */
export const rgArgs = (q: string) => ["--line-number", "--no-heading", "--color", "never", "-i", "-F", "--max-columns", "300", "-e", q, "--", "."];
/** Tracked and untracked files, not the ignored ones; binaries left out (`-I`). */
export const gitGrepArgs = (q: string) => ["grep", "-n", "-I", "-i", "-F", "--untracked", "--no-color", "-e", q];

export function parseMatches(out: string): { matches: Match[]; capped: boolean } {
  const matches: Match[] = [];
  let capped = false;
  for (const line of out.split("\n")) {
    const m = /^(.*?):(\d+):(.*)$/.exec(line.replace(/\r$/, ""));
    if (!m) continue;
    if (matches.length === MAX) {
      capped = true;
      break;
    }
    matches.push({ path: m[1].replace(/^\.[\\/]/, ""), line: Number(m[2]), text: m[3].trim() });
  }
  return { matches, capped };
}

/** rg did not run: missing on the machine, or not allowed. Then git grep is tried. */
function rgMissing(r: Result<ExecResult>): boolean {
  return !r.ok && ("refused" in r || /not found|no such file|cannot find|not recognized|ENOENT/i.test(r.error));
}

function failure(r: Result<ExecResult>, tool: string): { why: string; fix: string } {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    return { why: r.error, fix: "Check that the machine is connected, then press r." };
  }
  const stderr = r.value.stderr.trim();
  if (/not a git repository/i.test(stderr)) {
    return { why: "ripgrep (rg) is not installed and this folder is not a git repository.", fix: "Install ripgrep from https://github.com/BurntSushi/ripgrep, then press r." };
  }
  return { why: stderr || `${tool} exited with code ${r.value.code}.`, fix: "Fix what it says, then press r." };
}

/** Exit 1 is "no match" for both rg and git grep. */
export async function search(cwd: string, q: string): Promise<Found> {
  const rg = await exec("rg", rgArgs(q), { cwd });
  if (rg.ok && rg.value.code <= 1) return { ok: true, tool: "rg", ...parseMatches(rg.value.stdout) };
  if (!rgMissing(rg)) return { ok: false, ...failure(rg, "rg") };
  const gg = await exec("git", gitGrepArgs(q), { cwd });
  if (gg.ok && gg.value.code <= 1) return { ok: true, tool: "git grep", ...parseMatches(gg.value.stdout) };
  return { ok: false, ...failure(gg, "git grep") };
}
