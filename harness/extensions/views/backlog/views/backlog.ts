// What the Backlog view knows, apart from drawing: the tickets of a workspace, kept in `.orrery/backlog.json`
// there (the folder made when missing), each todo, doing or done; add, edit, move and delete one; start an agent on
// one (the ticket's text sent to the view's session through `agent.send`, the person asked first; or New session
// opened in the folder with the ticket as its first prompt, on an older app the text on the clipboard instead).

import { readTextFile, run, writeTextFile, type Agent } from "@getorrery/app";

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
  /** Lowercase, trimmed, unique; at most `MAX_TAGS`, each at most `MAX_TAG` characters. */
  tags: string[];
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

// The node's code first; the words only for a node from before the code (it sends none).
const missing = (r: { error: string; code?: string }) =>
  r.code === "missing" || (r.code === undefined && /os error 2\b|cannot find|no such file|not found/i.test(r.error));

export const MAX_TAGS = 8;
export const MAX_TAG = 24;

/** A tag as kept: trimmed and lowercase; undefined when empty or too long. */
export const tagOf = (s: string): string | undefined => {
  const t = s.trim().toLowerCase().replace(/^#/, "");
  return t && t.length <= MAX_TAG ? t : undefined;
};

/** `tags` plus each of `more` that passes the rules, in order, without repeats, at most `MAX_TAGS`. */
export function withTags(tags: string[], more: string[]): string[] {
  const out = [...tags];
  for (const m of more) {
    const t = tagOf(m);
    if (t && !out.includes(t) && out.length < MAX_TAGS) out.push(t);
  }
  return out;
}

/**
 * Typing in a tag field: each part before a comma is added; the text after the last comma stays typed, unless
 * `all` (enter) adds it too. `problem` says why a part was not added.
 */
export function takeTags(tags: string[], typed: string, all = false): { tags: string[]; rest: string; problem?: string } {
  const parts = typed.split(",");
  const rest = all ? "" : parts.pop()!;
  const next = withTags(tags, parts);
  const tried = parts.map((p) => p.trim()).filter(Boolean);
  const long = tried.find((p) => p.replace(/^#/, "").length > MAX_TAG);
  const problem = long
    ? `"${long}" is longer than ${MAX_TAG} characters: shorten it.`
    : tried.some((p) => !next.includes(tagOf(p)!))
      ? `A ticket holds at most ${MAX_TAGS} tags: remove one first.`
      : undefined;
  return { tags: next, rest, problem };
}

/** Every tag on `tickets`, sorted, with how many tickets hold it. */
export function tagCounts(tickets: Ticket[]): { tag: string; count: number }[] {
  const n = new Map<string, number>();
  for (const t of tickets) for (const g of t.tags) n.set(g, (n.get(g) ?? 0) + 1);
  return [...n].sort(([a], [b]) => a.localeCompare(b)).map(([tag, count]) => ({ tag, count }));
}

/** The tickets holding any of `tags`; all of them when `tags` is empty. */
export const byTags = (tickets: Ticket[], tags: string[]) => (tags.length ? tickets.filter((t) => t.tags.some((g) => tags.includes(g))) : tickets);

/**
 * The file's tickets; a ticket missing a field gets its default (an old file has no tags: none), one without a
 * title is dropped; fields this version does not know are kept, so saving does not lose them.
 */
export function parseBacklog(text: string): Ticket[] {
  const raw = JSON.parse(text);
  const list: unknown[] = Array.isArray(raw?.tickets) ? raw.tickets : [];
  return list.flatMap((t: any) => {
    if (!t || typeof t !== "object" || typeof t.title !== "string" || !t.title.trim()) return [];
    const state: State = t.state === "doing" || t.state === "done" ? t.state : "todo";
    const created = typeof t.created === "number" ? t.created : 0;
    const tags = Array.isArray(t.tags) ? withTags([], t.tags.filter((g: unknown) => typeof g === "string")) : [];
    return [{ ...t, id: typeof t.id === "string" && t.id ? t.id : newId(), title: t.title, notes: typeof t.notes === "string" ? t.notes : "", state, tags, created, updated: typeof t.updated === "number" ? t.updated : created }];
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
    if (missing(r)) return { ok: true, tickets: [] };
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

export const addTicket = (folder: string, title: string, notes: string, tags: string[] = [], now = Date.now()) =>
  change(folder, (ts) => [...ts, { id: newId(), title: title.trim(), notes: notes.trim(), state: "todo", tags: withTags([], tags), created: now, updated: now }]);

export type Edit = Partial<Pick<Ticket, "title" | "notes" | "tags" | "state">>;

/** Change some of a ticket's fields (title and notes trimmed, tags by the rules). */
export const editTicket = (folder: string, id: string, edit: Edit, now = Date.now()) =>
  change(folder, (ts) =>
    ts.map((t) =>
      t.id === id
        ? {
            ...t,
            ...edit,
            ...(edit.title !== undefined && { title: edit.title.trim() }),
            ...(edit.notes !== undefined && { notes: edit.notes.trim() }),
            ...(edit.tags && { tags: withTags([], edit.tags) }),
            updated: now,
          }
        : t,
    ),
  );

export const moveTicket = (folder: string, id: string, state: State, now = Date.now()) => editTicket(folder, id, { state }, now);

export const deleteTicket = (folder: string, id: string) => change(folder, (ts) => ts.filter((t) => t.id !== id));

/** The state before or after `s` (`-1` or `1`), or undefined at either end. */
export function step(s: State, by: -1 | 1): State | undefined {
  return STATES[STATES.findIndex((x) => x.state === s) + by]?.state;
}

/** The ticket as an agent's first prompt: its title, then its notes. */
export const promptOf = (t: Pick<Ticket, "title" | "notes">) => (t.notes ? `${t.title}\n\n${t.notes}` : t.title);

/** The button that types the ticket into the view's session: it names that session, as it is an existing one. */
export const sendLabel = (agent: Pick<Agent, "name"> | undefined) => (agent ? `Send to ${agent.name}` : "Send to the session");

const COPY = "or press Start in a new session (o), or Copy prompt (c) and paste it yourself";

/**
 * Start a session on a ticket: its text typed into `agent`'s terminal through `agent.send` (the app asks the person
 * first), and the ticket moved to doing only once the send was accepted. No session, a plain shell or a stopped one
 * send nothing.
 */
export async function startAgent(folder: string, t: Ticket, agent: Agent | undefined): Promise<Done<{ to: string }>> {
  if (!agent) return { ok: false, why: "No session to send the ticket to.", fix: `Open a session in ${folder}, then press Send again, ${COPY}.` };
  if (agent.state === "exited") return { ok: false, why: `${agent.name} has stopped.`, fix: `Restart it, then press Send again, ${COPY}.` };
  if (agent.run === null) return { ok: false, why: `${agent.name} is a plain shell: the ticket would run as a command.`, fix: `Start an agent there, then press Send again, ${COPY}.` };
  const r = await run("agent.send", [agent.id, promptOf(t)]);
  if (!r.ok) {
    if ("refused" in r) return { ok: false, ...r.refused };
    return { ok: false, why: `The ticket was not sent: ${r.error}`, fix: `Try again, ${COPY}.` };
  }
  if (t.state === "todo") {
    const m = await moveTicket(folder, t.id, "doing");
    if (!m.ok) return m;
  }
  return { ok: true, to: agent.name };
}

/**
 * Start an agent on a ticket in a new session: New session opened in the folder with the ticket as its first prompt
 * (`seeded`; starting it, and the send question, stay the person's), and the ticket moved to doing. An app that
 * does not take a prompt there (`shell.can agent.new.prompt` not true) gets the folder alone, the text on the
 * clipboard (`copied`) to paste by hand: the prompt is never glued to its folder.
 */
export async function startNew(folder: string, t: Ticket): Promise<Done<{ copied: boolean; seeded: boolean }>> {
  const can = await run("shell.can", ["agent.new.prompt"]);
  const seeded = can.ok && can.value === true;
  const c = seeded ? { ok: false } : await run("clipboard", [promptOf(t)]);
  const a = await run("agent.new", seeded ? [folder, promptOf(t)] : [folder]);
  if (!a.ok) {
    if ("refused" in a) return { ok: false, ...a.refused };
    return { ok: false, why: `New agent did not open: ${a.error}`, fix: `Open New agent (ctrl+space t) in ${folder}, then paste the ticket.` };
  }
  if (t.state === "todo") {
    const m = await moveTicket(folder, t.id, "doing");
    if (!m.ok) return m;
  }
  return { ok: true, copied: c.ok, seeded };
}

/** The ticket's text on the clipboard; false when the copy failed. */
export const copyPrompt = async (t: Ticket) => (await run("clipboard", [promptOf(t)])).ok;
