// The Backlog's state, shared by the terminal's drawing and the desktop's: the folder (the focused agent's), its
// tickets, the tag filter (this view's own, never saved), and each act with its outcome said.

import { agents, focused, notify, type Agent } from "@getorrery/app";
import { computed, effect, signal } from "@getorrery/app/ui";
import { addTicket, byTags, copyPrompt, deleteTicket, editTicket, loadBacklog, moveTicket, startAgent, startNew, step, tagCounts, titleProblem, type Edit, type Loaded, type Problem, type State, type Ticket } from "./backlog";

export function useBacklog() {
  const loaded = signal<Loaded | undefined>(undefined);
  const problem = signal<Problem | undefined>(undefined);
  const busy = signal(false);
  let last: Agent | undefined;
  /** The session the view belongs to: the focused agent, else the last one focused, else the first. */
  const agent = computed(() => (last = focused() ?? last ?? agents()[0]));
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
  const load = async () => {
    const f = folder();
    if (!f) return;
    loaded.set(await loadBacklog(f));
  };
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
    notify(r.copied ? "New agent is open. The ticket is on the clipboard: paste it once the agent runs." : "New agent is open. Copy the ticket's text into the agent once it runs.");
    void load();
  };
  const copy = async (t: Ticket) =>
    notify((await copyPrompt(t)) ? "The ticket is on the clipboard." : "The ticket was not copied: select its text and copy it by hand.");
  effect(() => {
    folder();
    void load();
  });
  return { loaded, problem, busy, folder, tickets, of, tags, filter, toggleTag, clearTags, load, save, update, move, remove, start, startNewSession, copy };
}

