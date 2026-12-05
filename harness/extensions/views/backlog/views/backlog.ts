// What the Backlog view knows, apart from drawing: the tickets of a workspace, kept in `.orrery/backlog.json`
// there (the folder made when missing), each todo, doing or done; add, edit, move and delete one; start an agent on
// one (New agent opened in the folder, the ticket's text on the clipboard to paste once it runs).

import { readTextFile, run, writeTextFile } from "@getorrery/app";

/** The view's icon: the one the board's Backlog draws in its header and empty state (the design set has no flag). */
export const ICON = "check-circle";

export type State = "todo" | "doing" | "done";
export const STATES: { state: State; title: string }[] = [
  { state: "todo", title: "To do" },
  { state: "doing", title: "Doing" },
  { state: "done", title: "Done" },
];

export interface Ticket {
  id: string;
  title: string;
  notes: string;
  state: State;
  /** Milliseconds since 1970. */
  created: number;
  updated: number;
}

export type Problem = { why: string; fix: string };
export type Loaded = { ok: true; tickets: Ticket[] } | ({ ok: false } & Problem);
type Done<T = {}> = ({ ok: true } & T) | ({ ok: false } & Problem);

const sep = (folder: string) => (folder.includes("\\") && !folder.includes("/") ? "\\" : "/");
export const dirOf = (folder: string) => `${folder.replace(/[\\/]+$/, "")}${sep(folder)}.orrery`;
export const fileOf = (folder: string) => `${dirOf(folder)}${sep(folder)}backlog.json`;

const missing = (e: string) => /os error 2\b|cannot find|no such file|not found/i.test(e);

/** The file's tickets; a ticket missing a field gets its default, one without a title is dropped. */
export function parseBacklog(text: string): Ticket[] {
  const raw = JSON.parse(text);
  const list: unknown[] = Array.isArray(raw?.tickets) ? raw.tickets : [];
  return list.flatMap((t: any) => {
    if (!t || typeof t.title !== "string" || !t.title.trim()) return [];
    const state: State = t.state === "doing" || t.state === "done" ? t.state : "todo";
    const created = typeof t.created === "number" ? t.created : 0;
    return [{ id: typeof t.id === "string" && t.id ? t.id : newId(), title: t.title, notes: typeof t.notes === "string" ? t.notes : "", state, created, updated: typeof t.updated === "number" ? t.updated : created }];
  });
}

export const serialize = (tickets: Ticket[]) => `${JSON.stringify({ version: 1, tickets }, null, 2)}\n`;

export function newId(): string {
  return `t${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
}

export async function loadBacklog(folder: string): Promise<Loaded> {
  const r = await readTextFile(fileOf(folder));
  if (!r.ok) {
    if ("refused" in r) return { ok: false, ...r.refused };
    if (missing(r.error)) return { ok: true, tickets: [] };
    return { ok: false, why: r.error, fix: "Check that the machine is connected, then press r." };
  }
  try {
    return { ok: true, tickets: parseBacklog(r.value) };
  } catch (e) {
    return { ok: false, why: `${fileOf(folder)} is not valid JSON (${(e as Error).message}).`, fix: "Fix or delete the file, then press r." };
  }
}

async function save(folder: string, tickets: Ticket[]): Promise<Done> {
  const file = fileOf(folder);
  let w = await writeTextFile(file, serialize(tickets));
  if (!w.ok && !("refused" in w)) {
    // First save in this folder: make `.orrery`, then write again.
    const m = await run("fs.mkdir", [dirOf(folder)]);
    if (!m.ok && "refused" in m) return { ok: false, ...m.refused };
    w = await writeTextFile(file, serialize(tickets));
  }
  if (w.ok) return { ok: true };
  if ("refused" in w) return { ok: false, ...w.refused };
  return { ok: false, why: `The backlog was not saved: ${w.error}`, fix: "Check that the folder can be written, then try again." };
}

/**
 * Read the file again, change it, write it: another window's change made since this one read is kept, not
 * overwritten (the last of two changes at the same moment still wins).
 */
export async function change(folder: string, edit: (tickets: Ticket[]) => Ticket[]): Promise<Loaded> {
  const l = await loadBacklog(folder);
  if (!l.ok) return l;
  const tickets = edit(l.tickets);
  const s = await save(folder, tickets);
  return s.ok ? { ok: true, tickets } : s;
}

export function titleProblem(title: string): string | undefined {
  return title.trim() ? undefined : "Give the ticket a title.";
}

export const addTicket = (folder: string, title: string, notes: string, now = Date.now()) =>
  change(folder, (ts) => [...ts, { id: newId(), title: title.trim(), notes: notes.trim(), state: "todo", created: now, updated: now }]);

export const editTicket = (folder: string, id: string, title: string, notes: string, now = Date.now()) =>
  change(folder, (ts) => ts.map((t) => (t.id === id ? { ...t, title: title.trim(), notes: notes.trim(), updated: now } : t)));

export const moveTicket = (folder: string, id: string, state: State, now = Date.now()) =>
  change(folder, (ts) => ts.map((t) => (t.id === id ? { ...t, state, updated: now } : t)));

export const deleteTicket = (folder: string, id: string) => change(folder, (ts) => ts.filter((t) => t.id !== id));

/** The state before or after `s` (`-1` or `1`), or undefined at either end. */
export function step(s: State, by: -1 | 1): State | undefined {
  return STATES[STATES.findIndex((x) => x.state === s) + by]?.state;
}

/** The ticket as an agent's first prompt: its title, then its notes. */
export const promptOf = (t: Pick<Ticket, "title" | "notes">) => (t.notes ? `${t.title}\n\n${t.notes}` : t.title);

/**
 * Start an agent on a ticket: the ticket's text to the clipboard, New agent opened in the folder (starting it, and
 * pasting the text, stay the person's), and the ticket moved to doing.
 */
export async function startAgent(folder: string, t: Ticket): Promise<Done<{ copied: boolean }>> {
  const c = await run("clipboard", [promptOf(t)]);
  const a = await run("agent.new", [folder]);
  if (!a.ok) {
    if ("refused" in a) return { ok: false, ...a.refused };
    return { ok: false, why: `New agent did not open: ${a.error}`, fix: `Open New agent (ctrl+space t) in ${folder}, then paste the ticket.` };
  }
  if (t.state === "todo") {
    const m = await moveTicket(folder, t.id, "doing");
    if (!m.ok) return m;
  }
  return { ok: true, copied: c.ok };
}
