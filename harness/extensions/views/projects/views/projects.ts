// What the Projects panel knows, apart from drawing: group the saved agents under their projects, filter and fold
// them into the rows it shows, what a row can do (Resume, Run, Remove) and what its keys say (decisions 0159
// §6-§8, 0162).

import * as app from "@getorrery/app";
import { run } from "@getorrery/app";

import type { Project, SavedAgent } from "@getorrery/app";
export type { Project, SavedAgent };

export const projects = (): Project[] => app.projects();
export const savedAgents = (): SavedAgent[] => app.savedAgents();

/** The group key of the agents with no project (or one naming no `[[projects]]`); no project name has a NUL. */
export const NO_PROJECT = "\0none";

export type Line =
  | { kind: "project"; key: string; name: string; path?: string; folded: boolean }
  | { kind: "agent"; key: string; agent: SavedAgent };

/**
 * The rows, in config order: each project, then its agents under it unless folded; the agents with no project last,
 * under "No project". A filter (any case) keeps a project whose name matches with all its agents, and an agent whose
 * name matches under its project; while filtering, folds are ignored so every match shows.
 */
export function lines(ps: Project[], as: SavedAgent[], filter: string, folded: ReadonlySet<string>): Line[] {
  const known = new Set(ps.map((p) => p.name));
  const groups: { key: string; name: string; path?: string }[] = [...ps.map((p) => ({ key: p.name, name: p.name, path: p.path }))];
  const loose = as.filter((a) => !a.project || !known.has(a.project));
  if (loose.length) groups.push({ key: NO_PROJECT, name: "No project" });
  const q = filter.trim().toLowerCase();
  const hit = (s: string) => s.toLowerCase().includes(q);
  const out: Line[] = [];
  for (const g of groups) {
    const mine = g.key === NO_PROJECT ? loose : as.filter((a) => a.project === g.key);
    const shown = !q || (g.key !== NO_PROJECT && hit(g.name)) ? mine : mine.filter((a) => hit(a.name));
    if (q && shown.length === 0 && !(g.key !== NO_PROJECT && hit(g.name))) continue;
    const isFolded = !q && folded.has(g.key);
    out.push({ kind: "project", key: g.key, name: g.name, path: g.path, folded: isFolded });
    if (!isFolded) for (const a of shown) out.push({ kind: "agent", key: `agent:${a.name}`, agent: a });
  }
  return out;
}

/** `key` folded if open, open if folded. */
export function toggleFold(folded: ReadonlySet<string>, key: string): Set<string> {
  const next = new Set(folded);
  if (!next.delete(key)) next.add(key);
  return next;
}

// ── What a row can do ───────────────────────────────────────────────────────

export type Action = "resume" | "run" | "remove";
export const LABEL: Record<Action, string> = { resume: "Resume", run: "Run", remove: "Remove" };

/**
 * A row's actions, the one `enter` does first. An agent with a session resumes it; any agent runs with a new
 * session in its folder; one whose folder is gone can only be removed. A project can be removed (its agents stay,
 * with no project); "No project" is no project.
 */
export function actionsOn(line: Line | undefined): Action[] {
  if (!line) return [];
  if (line.kind === "project") return line.key === NO_PROJECT ? [] : ["remove"];
  if (line.agent.missing) return ["remove"];
  return line.agent.session ? ["resume", "run", "remove"] : ["run", "remove"];
}

/** An agent's icon: its launcher's, or the first letter of the launcher's id when it is not installed. */
export function iconOf(a: SavedAgent): { glyph: string; color?: string } {
  return a.icon ?? { glyph: (a.launcher[0] ?? "·").toUpperCase() };
}

/**
 * The panel's last row: the keys of the selected row, or of the question Remove asks. `↵` is enter: the row is
 * 28 cells in the panel's default width, and `enter resume · n run · x remove` is 31.
 */
export function hintFor(line: Line | undefined, asking: boolean): string {
  if (asking) return "y remove · n keep";
  const acts = actionsOn(line);
  const keys: string[] = [];
  if (line?.kind === "project") keys.push("↵ fold");
  else if (acts[0] === "resume") keys.push("↵ resume", "n run");
  else if (acts[0] === "run") keys.push("↵ run");
  if (acts.includes("remove")) keys.push("x remove");
  return keys.length ? keys.join(" · ") : "/ filter";
}

export type Enter = { fold: string } | { act: "resume" | "run" } | { say: string };

/** Enter on a project folds it; on an agent resumes it (or runs it, with no session); folder gone: what to do. */
export function enterOn(line: Line | undefined): Enter | undefined {
  if (!line) return undefined;
  if (line.kind === "project") return { fold: line.key };
  const a = line.agent;
  if (a.missing) return { say: `${a.name}: its folder is gone (${a.folder}). Bring the folder back, or remove the agent (x).` };
  return { act: a.session ? "resume" : "run" };
}

export type Done = { ok: true; resumed?: boolean } | { ok: false; why: string; fix: string };

const done = (r: Awaited<ReturnType<typeof run>>, what: string, fix: string): Done => {
  if (r.ok) return { ok: true, resumed: (r.value as { resumed?: boolean } | null)?.resumed };
  if ("refused" in r) return { ok: false, ...r.refused };
  return { ok: false, why: `${what}: ${r.error}`, fix };
};

/** The saved agent's tab, at once (decision 0162): its session goes on, or `fresh` starts a new one in its folder. */
export async function openAgent(name: string, fresh: boolean): Promise<Done> {
  const r = await run("agent.open", fresh ? [`saved:${name}`, "new"] : [`saved:${name}`]);
  return done(r, `${name} did not open`, "Install the agent's launcher if it is missing, or open New agent (ctrl+space t).");
}

/** Out of `config-ade.toml`; its folder and its CLI's session stay, and a project's agents too. */
export async function removeSaved(kind: "agent" | "project", name: string): Promise<Done> {
  const r = await run("saved.remove", [kind, name]);
  return done(r, `${name} was not removed`, "Fix what it says, or delete its entry from config-ade.toml.");
}

/** What a removal says once done. */
export function removedText(line: Line): string {
  return line.kind === "project"
    ? `✓ ${line.name} removed. Its agents stay, under No project.`
    : `✓ ${line.agent.name} removed. Its folder and its session are kept.`;
}
