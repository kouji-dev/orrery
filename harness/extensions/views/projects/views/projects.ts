// What the Projects panel knows, apart from drawing: group the saved agents under their projects, filter and fold
// them into the rows it shows, what a row can do (Resume, Run, Remove) and what its keys say (decisions 0159
// §6-§8, 0162), and Add project's three ways: an existing folder, a clone, a new repository (git through `exec`).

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

export type Action = "resume" | "run" | "here" | "remove";
export const LABEL: Record<Action, string> = { resume: "Resume", run: "Run", here: "New agent here", remove: "Remove" };

/**
 * A row's actions, the one `enter` does first. An agent with a session resumes it; any agent runs with a new
 * session in its folder; one whose folder is gone can only be removed. A project can be removed (its agents stay,
 * with no project); "No project" is no project.
 */
export function actionsOn(line: Line | undefined): Action[] {
  if (!line) return [];
  if (line.kind === "project") return line.key === NO_PROJECT ? [] : line.path ? ["here", "remove"] : ["remove"];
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
  if (acts.includes("here")) keys.push("n agent");
  else if (acts[0] === "resume") keys.push("↵ resume", "n run");
  else if (acts[0] === "run") keys.push("↵ run");
  if (acts.includes("remove")) keys.push("x remove");
  // Add project's key where the row leaves room for it.
  if (acts.length === 0) keys.push(line ? "a add project" : "/ filter · a add project");
  return keys.join(" · ");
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

/** New agent, its folder filled in with the project's (the old ADE's "Spawn agent here"); Start stays the person's. */
export async function newAgentHere(path: string): Promise<Done> {
  const r = await run("agent.new", [path]);
  return done(r, "New agent did not open", `Open New agent (ctrl+space t) and type ${path}.`);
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

export type Added = { ok: true; name: string } | { ok: false; why: string; fix: string };

// ── Add project: an existing folder, a clone, or a new repository ───────────

export type AddKind = "folder" | "clone" | "new";
export const ADD_KINDS: AddKind[] = ["folder", "clone", "new"];
export const ADD_LABEL: Record<AddKind, string> = { folder: "Existing folder", clone: "Clone", new: "New" };
/** The terminal's: the three fit the panel's 28 cells. */
export const ADD_SHORT: Record<AddKind, string> = { folder: "Folder", clone: "Clone", new: "New" };

export type Problem = { why: string; fix: string };

const ABSOLUTE = /^(?:[A-Za-z]:[\\/]|\\\\|\/)/;
/** Trailing separators off, a root (`/`, `C:\`) kept. */
const trimDir = (d: string) => d.trim().replace(/([^\\/:])[\\/]+$/, "$1");

/** `name` under `parent`, with the separator the parent already uses. */
export function joinDir(parent: string, name: string): string {
  const p = trimDir(parent);
  const sep = p.includes("\\") && !p.includes("/") ? "\\" : "/";
  return p.endsWith(sep) ? p + name : `${p}${sep}${name}`;
}

/** The folder holding `path`: where a new project goes by default, beside the focused agent's. */
export function parentDir(path: string | undefined): string {
  const p = trimDir(path ?? "");
  const cut = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  return cut < 0 ? "" : trimDir(p.slice(0, cut + 1));
}

/** Why git cannot clone `url`, told before it runs; undefined for a shape git takes. */
export function urlProblem(url: string): Problem | undefined {
  const u = url.trim();
  const fix = "Copy the URL from the repository's Clone button: https://…, ssh://…, git@host:org/repo, or a folder's full path.";
  if (!u) return { why: "Type the repository's URL.", fix };
  if (/\s/.test(u)) return { why: "A repository URL has no spaces.", fix };
  // git would read it as one of its options.
  if (u.startsWith("-")) return { why: "A repository URL cannot start with -.", fix };
  if (/^https:\/\/[^/\s]+\/\S+/.test(u) || /^ssh:\/\/[^/\s]+\/\S+/.test(u) || /^[\w.-]+@[\w.-]+:[^/\\]\S*$/.test(u)) return undefined;
  if (/^file:\/\/\//.test(u) || ABSOLUTE.test(u)) return undefined;
  if (/^http:\/\//.test(u)) return { why: "Plain http is refused: it sends the code unencrypted.", fix: "Use the repository's https:// URL." };
  if (/^[\w.-]+$/.test(u) || u.startsWith(".")) return { why: `${u} is a relative path.`, fix: "Type the repository folder's full path, or its URL." };
  return { why: `${u} is not a URL git can clone.`, fix };
}

/** The folder a clone makes: the URL's last part, `.git` taken off. */
export function repoName(url: string): string {
  const last = url.trim().replace(/[\\/]+$/, "").split(/[\\/:]/).pop() ?? "";
  return last.replace(/\.git$/i, "");
}

/** Why `name` cannot be one new folder. */
export function nameProblem(name: string): Problem | undefined {
  const n = name.trim();
  if (!n) return { why: "Type the new folder's name.", fix: "A name such as my-app." };
  if (/[\\/]/.test(n)) return { why: `${n} is a path: a name is one folder.`, fix: "Type the folder it goes into in its own field, and only the name here." };
  if (n === "." || n.includes("..")) return { why: `${n} is not a folder name: it holds . or ..`, fix: "Type a plain name, such as my-app." };
  if (/[<>:"|?*\x00-\x1f]/.test(n)) return { why: `${n} holds a character a folder name cannot have.`, fix: "Use letters, digits, - and _ ." };
  // git would read it as one of its options.
  if (n.startsWith("-")) return { why: `${n} starts with -.`, fix: "Start the name with a letter or a digit." };
  return undefined;
}

/** Why `parent` cannot hold a new project. */
export function parentProblem(parent: string): Problem | undefined {
  const p = parent.trim();
  if (!p) return { why: "Type the folder it goes into.", fix: "Its full path, such as C:\\code or ~/code written out." };
  if (!ABSOLUTE.test(p)) return { why: `${p} is not a full path.`, fix: "Type the folder's full path, from the drive or /." };
  return undefined;
}

/** A project is saved on this computer, so git must run here, not on a remote agent's machine. */
function elsewhere(): Problem | undefined {
  const m = app.focused()?.machine;
  if (m && m !== "local") return { why: `The focused agent runs on ${m}; a project is added on this computer.`, fix: "Focus an agent on this computer, or close the remote tab, then try again." };
  return undefined;
}

const NO_GIT: Problem = { why: "git is not installed on this computer.", fix: "Install git (git-scm.com), check `git --version` works in a terminal, then try again." };

/** What git said, as a problem with its fix: the target in use, sign-in, network, or its own words. */
export function gitProblem(stderr: string, target: string): Problem {
  const said =
    stderr
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l && !/^Cloning into/.test(l))
      .slice(-2)
      .join(" ") || "it stopped and said nothing";
  if (/already exists and is not an empty directory/i.test(stderr)) return { why: `${target} already exists and is not empty.`, fix: "Pick another folder to clone into, or add that one with Existing folder." };
  if (/Authentication failed|could not read (Username|Password)|terminal prompts disabled|Permission denied \(publickey|Repository not found|error: 40[13]|Host key verification failed/i.test(stderr))
    return { why: `git could not sign in: ${said}`, fix: "Sign in with your git credential helper (or add your SSH key) and check the URL, then try again." };
  if (/Could not resolve host|Failed to connect|Connection (timed out|refused|reset)|Network is unreachable|Operation timed out|unable to access/i.test(stderr))
    return { why: `git could not reach the repository: ${said}`, fix: "Check your network connection and the URL, then try again." };
  return { why: `git: ${said}`, fix: "Fix what git says, then try again." };
}

/** Why a git run did not end well, or undefined when it did. */
function ranProblem(r: app.Result<app.ExecResult>, target: string, parent: string): Problem | undefined {
  if (r.ok) {
    if (typeof r.value.code !== "number") return { why: "git was stopped before it ended.", fix: `Delete ${target} if part of it is there, then try again.` };
    return r.value.code === 0 ? undefined : gitProblem(r.value.stderr, target);
  }
  if ("refused" in r) return r.refused;
  if (/could not run/i.test(r.error)) return NO_GIT;
  if (/is not a folder/i.test(r.error)) return { why: `${parent} does not exist on this computer.`, fix: "Make that folder first, or type one that exists." };
  return { why: `git did not run: ${r.error}`, fix: "Try again; if it goes on, add the folder with Existing folder after running git yourself." };
}

/**
 * Clone `url` into a folder named after it under `parent`, then save it as a project. Nothing runs when the URL,
 * the parent or the name it gives is refused; git itself refuses a folder there already that is not empty.
 */
export async function cloneProject(url: string, parent: string): Promise<Added> {
  const u = url.trim();
  const p = trimDir(parent);
  const bad = urlProblem(u) ?? parentProblem(p) ?? elsewhere();
  if (bad) return { ok: false, ...bad };
  const name = repoName(u);
  const nb = nameProblem(name);
  if (nb) return { ok: false, why: `The URL gives no usable folder name: ${nb.why}`, fix: "Clone it yourself into a folder you name, then add it with Existing folder." };
  const target = joinDir(p, name);
  // `--`: whatever the URL is, git reads it as the repository.
  const r = await app.exec("git", ["clone", "--", u, name], { cwd: p });
  const f = ranProblem(r, target, p);
  return f ? { ok: false, ...f } : addProject(target);
}

/** Make `parent`/`name` a new git repository (git makes the folder), then save it as a project. */
export async function newProject(parent: string, name: string): Promise<Added> {
  const p = trimDir(parent);
  const n = name.trim();
  const bad = parentProblem(p) ?? nameProblem(n) ?? elsewhere();
  if (bad) return { ok: false, ...bad };
  const target = joinDir(p, n);
  // shortcut: "is there a folder" read from exec refusing a missing cwd; a node answer that says it plainly would be better.
  const there = await app.exec("git", ["--version"], { cwd: target });
  if (there.ok) return { ok: false, why: `${target} already exists.`, fix: "Pick another name, or add that folder with Existing folder." };
  if ("refused" in there) return { ok: false, ...there.refused };
  if (!/is not a folder/i.test(there.error)) return { ok: false, ...(ranProblem(there, target, p) as Problem) };
  const r = await app.exec("git", ["init", n], { cwd: p });
  const f = ranProblem(r, target, p);
  return f ? { ok: false, ...f } : addProject(target);
}

/** What the last row says while Add project is open. */
export function addHint(kind: AddKind | "choose", busy: boolean): string {
  if (kind === "choose") return "f folder · c clone · n new";
  if (busy) return kind === "clone" ? "Cloning… git is running" : kind === "new" ? "Creating…" : "Adding…";
  return `↵ ${kind === "folder" ? "add" : kind === "clone" ? "clone" : "create"} · esc cancel`;
}

/** Save a folder as a project (named after it, by the app); one saved already answers the name it has. */
export async function addProject(folder: string): Promise<Added> {
  const f = folder.trim();
  if (!f) return { ok: false, why: "Type the project's folder.", fix: "Type its full path, or use this agent's folder." };
  const r = await run("saved.add", ["project", f]);
  if (r.ok) return { ok: true, name: String((r.value as { name?: string } | null)?.name ?? f) };
  if ("refused" in r) return { ok: false, ...r.refused };
  return { ok: false, why: `${f} was not added: ${r.error}`, fix: "Check the path, or add a [[projects]] entry to config-ade.toml." };
}
