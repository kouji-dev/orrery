// What an agent can ask of Backlog with `orrery command run backlog.<id>` (decision 0186, exposed by 0188; audit
// B24): list, add, edit and move tickets of the asking session's folder, through the view's own file functions.
// `orrery.toml` repeats the descriptors (`toToml`; test/actions.test.ts keeps the two equal). Registered by the
// panel's entry (`panel.tsx`), which the terminal and the desktop both load.

import { agents, command, focused, type Action, type ActionField, type Caller } from "@getorrery/app";
import { cleanup } from "@getorrery/app/ui";
import { addTicket, editTicket, loadBacklog, moveTicket, STATES, titleProblem, type Edit, type State, type Ticket } from "./backlog";

const CALL = " Acts on the backlog of the session that runs it, else the focused session's.";
const id: ActionField = { type: "string", description: "A ticket's id, as `list` gives it." };
const state: ActionField = { type: "string", description: "todo, doing or done." };
const tags: ActionField = { type: "array", description: "Tags (strings): lowercase, at most 8, each at most 24 characters.", optional: true };

export const SPECS: (Action & { exposed: true })[] = [
  {
    id: "backlog.list",
    title: "Backlog: list tickets",
    description: "Lists the tickets with their id, title, notes, state and tags, all of them or those in one state." + CALL,
    input: { state: { type: "string", description: "todo, doing or done; all when absent.", optional: true } },
    returns: { tickets: { type: "array", description: "Objects { id, title, notes, state, tags }, in the file's order." } },
    exposed: true,
  },
  {
    id: "backlog.add",
    title: "Backlog: add a ticket",
    description: "Adds a ticket to do, with a title and optional notes and tags, and returns its id." + CALL,
    input: { title: "string", notes: { type: "string", optional: true }, tags },
    returns: { id: "string" },
    exposed: true,
  },
  {
    id: "backlog.edit",
    title: "Backlog: edit a ticket",
    description: "Changes a ticket's title, notes or tags; a field left out stays as it is." + CALL,
    input: { id, title: { type: "string", optional: true }, notes: { type: "string", optional: true }, tags },
    returns: { id: "string" },
    exposed: true,
  },
  {
    id: "backlog.move",
    title: "Backlog: move a ticket",
    description: "Moves a ticket to another state: todo, doing or done." + CALL,
    input: { id, state },
    returns: { id: "string", state: "string" },
    exposed: true,
  },
];

const q = (s: string) => JSON.stringify(s);
const inline = (f: ActionField) => {
  if (typeof f === "string") return q(f);
  const parts = [`type = ${q(f.type)}`];
  if (f.description !== undefined) parts.push(`description = ${q(f.description)}`);
  if (f.optional) parts.push("optional = true");
  return `{ ${parts.join(", ")} }`;
};

/** The manifest's text for every action: paste it, or let the test compare it. */
export function toToml(specs: Action[] = SPECS): string {
  return specs
    .map((s) => {
      const name = s.id.replace(/^backlog\./, "");
      const out = [`[action.${name}]`, `title       = ${q(s.title)}`, `description = ${q(s.description)}`, "exposed     = true"];
      for (const [k, t] of [["input", s.input], ["returns", s.returns]] as const) {
        if (t) out.push("", `[action.${name}.${k}]`, ...Object.entries(t).map(([n, f]) => `${n} = ${inline(f)}`));
      }
      return out.join("\n");
    })
    .join("\n\n");
}

/** Refuse the call: what is wrong, then what to do, in one message the caller reads. */
function refuse(p: { why: string; fix: string }): never {
  throw new Error(`${p.why} ${p.fix}`);
}

/** The folder of the session that asked (its terminal id), else of the focused one. */
function folderOf(caller: Caller): string {
  const asked = caller.session;
  const a = asked ? agents().find((x) => x.id === asked) : focused();
  if (!a) refuse(asked ? { why: `Session ${asked} is not open in the app.`, fix: "Run it from a terminal of a session the window shows." } : { why: "No session is focused.", fix: "Focus a session in the app, then run it again." });
  return a.cwd;
}

const stateOf = (v: unknown): State => {
  if (!STATES.some((s) => s.state === v)) refuse({ why: `\`${String(v)}\` is not a state.`, fix: "Pass todo, doing or done." });
  return v as State;
};
const tagsOf = (v: unknown): string[] | undefined => {
  if (v === undefined) return undefined;
  if (!Array.isArray(v) || v.some((x) => typeof x !== "string")) refuse({ why: "`tags` must be a list of strings.", fix: 'Pass tags like ["ui", "bug"].' });
  return v as string[];
};
const titled = (v: unknown) => {
  const bad = titleProblem(String(v ?? ""));
  if (bad) refuse({ why: bad, fix: "Pass a title that is not empty." });
  return String(v);
};
const slim = (t: Ticket) => ({ id: t.id, title: t.title, notes: t.notes, state: t.state, tags: t.tags });
/** The edit's result: refused when the ticket is not in the file (the file is written either way, unchanged). */
const known = (tickets: Ticket[], wanted: string) => {
  if (!tickets.some((t) => t.id === wanted)) refuse({ why: `There is no ticket ${wanted}.`, fix: "Pass an id `backlog.list` gives." });
};

type Handler = (input: Record<string, unknown>, folder: string) => Promise<unknown>;
const handlers: Record<string, Handler> = {
  async list(input, folder) {
    const l = await loadBacklog(folder);
    if (!l.ok) refuse(l);
    const only = input.state === undefined ? undefined : stateOf(input.state);
    return { tickets: l.tickets.filter((t) => !only || t.state === only).map(slim) };
  },
  async add(input, folder) {
    const title = titled(input.title);
    const r = await addTicket(folder, title, typeof input.notes === "string" ? input.notes : "", tagsOf(input.tags) ?? []);
    if (!r.ok) refuse(r);
    return { id: r.tickets[r.tickets.length - 1].id };
  },
  async edit(input, folder) {
    const want = String(input.id ?? "");
    const l = await loadBacklog(folder);
    if (!l.ok) refuse(l);
    known(l.tickets, want);
    const edit: Edit = {};
    if (input.title !== undefined) edit.title = titled(input.title);
    if (typeof input.notes === "string") edit.notes = input.notes;
    const t = tagsOf(input.tags);
    if (t) edit.tags = t;
    const r = await editTicket(folder, want, edit);
    if (!r.ok) refuse(r);
    return { id: want };
  },
  async move(input, folder) {
    const want = String(input.id ?? "");
    const to = stateOf(input.state);
    const l = await loadBacklog(folder);
    if (!l.ok) refuse(l);
    known(l.tickets, want);
    const r = await moveTicket(folder, want, to);
    if (!r.ok) refuse(r);
    return { id: want, state: to };
  },
};

/** Add every action; each removes itself when the view closes. */
export function registerActions() {
  for (const spec of SPECS) {
    const name = spec.id.replace(/^backlog\./, "");
    cleanup(command(spec, (input: Record<string, unknown>, caller: Caller) => handlers[name](input, folderOf(caller))));
  }
}
