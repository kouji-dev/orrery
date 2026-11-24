// What the Projects panel knows, apart from drawing: group the saved agents under their projects, filter and fold
// them into the rows it shows, and what Enter does on a row (decision 0159 §6-§8).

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

export type Enter = { fold: string } | { open: string } | { say: string };

/** Enter on a project folds it; on an agent opens it, unless its folder is gone: then it says what to do instead. */
export function enterOn(line: Line | undefined): Enter | undefined {
  if (!line) return undefined;
  if (line.kind === "project") return { fold: line.key };
  const a = line.agent;
  if (a.missing) {
    return { say: `${a.name}: its folder is gone (${a.folder}). Bring the folder back, or remove the agent from config-ade.toml.` };
  }
  return { open: a.name };
}

/** New agent, filled in with the saved agent; starting it stays the person's act there (decision 0159 §6). */
export async function openSaved(name: string): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await run("new-agent", [`saved:${name}`]);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  return { ok: false, why: `New agent did not open: ${r.error}`, fix: "Install the agent's launcher if it is missing, or open New agent (ctrl+space t)." };
}
