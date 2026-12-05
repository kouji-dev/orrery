// The Backlog's state, shared by the terminal's drawing and the desktop's: the folder (the focused agent's), its
// tickets, and each act with its outcome said.

import { agents, focused, notify, type Agent } from "@getorrery/app";
import { computed, effect, signal } from "@getorrery/app/ui";
import { addTicket, deleteTicket, editTicket, loadBacklog, moveTicket, startAgent, step, titleProblem, type Loaded, type Problem, type State, type Ticket } from "./backlog";

export function useBacklog() {
  const loaded = signal<Loaded | undefined>(undefined);
  const problem = signal<Problem | undefined>(undefined);
  const busy = signal(false);
  let last: Agent | undefined;
  const folder = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const tickets = () => {
    const l = loaded();
    return l?.ok ? l.tickets : [];
  };
  const of = (s: State) => tickets().filter((t) => t.state === s);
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
  const save = (editing: string | undefined, title: string, notes: string) => {
    const bad = titleProblem(title);
    if (bad) return problem.set({ why: bad, fix: "Type a title, then save." }), Promise.resolve(false);
    return act((f) => (editing ? editTicket(f, editing, title, notes) : addTicket(f, title, notes)));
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
    const r = await startAgent(f, t);
    busy.set(false);
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    notify(r.copied ? "New agent is open. The ticket is on the clipboard: paste it once the agent runs." : "New agent is open. Copy the ticket's text into the agent once it runs.");
    void load();
  };
  effect(() => {
    folder();
    void load();
  });
  return { loaded, problem, busy, folder, tickets, of, load, save, move, remove, start };
}

