// The Backlog's state, shared by the terminal's drawing and the desktop's: the folder (the focused agent's), its
// tickets, the tag filter (this view's own, never saved), and each act with its outcome said.

import { desk, followed, live, notify } from "@getorrery/app";
import { cleanup, computed, effect, signal } from "@getorrery/app/ui";
import { addTicket, byTags, copyPrompt, deleteTicket, editTicket, fileOf, loadBacklog, moveTicket, startAgent, startNew, step, tagCounts, titleProblem, type Edit, type Loaded, type Problem, type State, type Ticket } from "./backlog";

export function useBacklog() {
  const loaded = signal<Loaded | undefined>(undefined);
  const problem = signal<Problem | undefined>(undefined);
  const busy = signal(false);
  /** The session the view belongs to: the focused agent, else the last one focused, else the first. */
  const agent = computed(() => followed());
  const folder = computed(() => agent()?.cwd);
  const tickets = () => {
    const l = loaded();
    return l?.ok ? l.tickets : [];
  };
  /** The tags pressed in the filter row; one no ticket holds any more is dropped. */
  const picked = signal<string[]>([]);
  const tags = computed(() => tagCounts(tickets()));
  const filter = () => picked().filter((g) => tags().some((x) => x.tag === g));
  const toggleTag = (g: string) => picked.update((p) => (p.includes(g) ? p.filter((x) => x !== g) : [...p, g]));
  const clearTags = () => picked.set([]);
  const of = (s: State) => byTags(tickets(), filter()).filter((t) => t.state === s);
  // The file read for the folder followed, and again when it changes (another window, an agent, a hand edit) while the
  // view is shown. shortcut: a folder with no backlog yet has no file to watch; its first save is seen at the next show.
  const feed = live(folder, loadBacklog, (l) => loaded.set(l), { watchOf: async (dir) => fileOf(dir) });
  const load = feed.now;
  cleanup(feed.stop);
  /** One act: busy while it runs; its tickets shown after, or its problem. */
  const act = async (fn: (f: string) => Promise<Loaded>, done?: string) => {
    const f = folder();
    if (!f || busy()) return false;
    busy.set(true);
    const r = await fn(f);
    busy.set(false);
    if (!r.ok) return problem.set(r), false;
    problem.set(undefined);
    loaded.set(r);
    if (done) notify(done);
    return true;
  };
  const save = (editing: string | undefined, title: string, notes: string, tags: string[] = []) => {
    const bad = titleProblem(title);
    if (bad) return problem.set({ why: bad, fix: "Type a title, then save." }), Promise.resolve(false);
    return act((f) => (editing ? editTicket(f, editing, { title, notes, tags }) : addTicket(f, title, notes, tags)));
  };
  /** Change some of one ticket's fields (the ticket page). */
  const update = (t: Ticket, edit: Edit) => {
    const bad = edit.title !== undefined ? titleProblem(edit.title) : undefined;
    if (bad) return problem.set({ why: bad, fix: "Type a title, then press enter." }), Promise.resolve(false);
    return act((f) => editTicket(f, t.id, edit));
  };
  const move = (t: Ticket, by: -1 | 1) => {
    const to = step(t.state, by);
    return to ? act((f) => moveTicket(f, t.id, to)) : Promise.resolve(false);
  };
  const remove = (t: Ticket) => act((f) => deleteTicket(f, t.id), `Ticket deleted: ${t.title}`);
  const start = async (t: Ticket) => {
    const f = folder();
    if (!f || busy()) return;
    busy.set(true);
    const r = await startAgent(f, t, agent());
    busy.set(false);
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    notify(`Ticket sent to ${r.to}.`);
    void load();
  };
  const startNewSession = async (t: Ticket) => {
    const f = folder();
    if (!f || busy()) return;
    busy.set(true);
    const r = await startNew(f, t);
    busy.set(false);
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    notify(r.seeded ? "New session is open with the ticket as its first prompt: pick an agent, then Create." : r.copied ? "New session is open. The ticket is on the clipboard: paste it once the agent runs." : "New session is open. Copy the ticket's text into the agent once it runs.");
    void load();
  };
  const copy = async (t: Ticket) =>
    notify((await copyPrompt(t)) ? "The ticket is on the clipboard." : "The ticket was not copied: select its text and copy it by hand.");
  // Read and watched only while shown: hidden, nothing runs, and the view reads once when it is shown again.
  effect(() => feed.sync(folder(), desk.self.shown()));
  return { loaded, problem, busy, agent, folder, tickets, of, tags, filter, toggleTag, clearTags, load, save, update, move, remove, start, startNewSession, copy };
}

