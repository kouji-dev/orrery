// What an agent can ask of Review with `orrery command run review.<id>` (decision 0186, exposed by 0188; audit B24):
// list the changed files and the comments queued for the asking session, or queue a comment on a file. Sending stays
// the person's act (Send, or OK in Feedback). In an app that keeps the comments (`threads`) the agent writes in them
// itself, under its session's name (`orrery.thread.add`, decision 0218): a queued one would go back to it as Review's. `review.comment` is the older string command other views run; these are
// named apart so the two never meet. `orrery.toml` repeats the descriptors (`toToml`; test/actions.test.ts keeps the
// two equal). Registered by the panel's entry (`panel.tsx`), which the terminal and the desktop both load.

import { agents, command, focused, type Action, type ActionField, type Agent, type Caller } from "@getorrery/app";
import { cleanup } from "@getorrery/app/ui";
import { addPlaceComment, commentProblem, loadList, putAgent, readQueue, saveQueue, threads } from "./review";

const CALL = " Acts on the session that runs it, else the focused session.";

export const SPECS: (Action & { exposed: true })[] = [
  {
    id: "review.list",
    title: "Review: list changes and comments",
    description: "Lists the files changed since the last commit, with their line counts, of the session's repository. Only reads." + CALL,
    returns: {
      files: { type: "array", description: "Objects { path, added, deleted, binary, isNew }; path is from the repository's top." },
      more: { type: "number", description: "New files past the first 20, not listed." },
      comments: { type: "array", description: "Objects { path, where, text } in an app older than comments; empty in this one: run orrery.thread.list." },
    },
    exposed: true,
  },
  {
    id: "review.add",
    title: "Review: add a comment",
    description: "In an app older than comments, queues a review comment on a file, or on one of its lines, for the person to read and send. In this one it is refused: run orrery.thread.add." + CALL,
    input: {
      path: { type: "string", description: "The file, from the repository's top, as review.list gives it." },
      text: { type: "string", description: "The comment." },
      line: { type: "number", description: "The line it is on, from 1; the whole file when absent.", optional: true },
    },
    returns: { queued: { type: "number", description: "Comments now queued for the session." } },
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
      const name = s.id.replace(/^review\./, "");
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
  throw new Error(`${p.why} ${p.fix}`.trim());
}

/** The session that asked (its terminal id), else the focused one; as Search's actions. */
function sessionOf(caller: Caller): Agent {
  const id = caller.session;
  const a = id ? agents().find((x) => x.id === id) : focused();
  if (!a) refuse(id ? { why: `Session ${id} is not open in the app.`, fix: "Run it from a terminal of a session the window shows." } : { why: "No session is focused.", fix: "Focus a session in the app, then run it again." });
  return a;
}

const handlers: Record<string, (input: Record<string, unknown>, a: Agent) => Promise<unknown>> = {
  async list(_i, a) {
    // `exec` runs on the focused agent's machine: another machine's folder would be read on the wrong one.
    const f = focused();
    if (f && f.machine !== a.machine) refuse({ why: `Session ${a.id} runs on ${a.machine}, but git runs on the focused session's machine (${f.machine}).`, fix: `Focus a session on ${a.machine}, or open this tab again from it, then run it again.` });
    const l = await loadList(a.cwd);
    if (!l.ok) refuse(l);
    const comments = (readQueue()[a.id]?.comments ?? []).map((c) => ({ path: c.path, where: c.where, text: c.text }));
    return { files: l.files.map((x) => ({ path: x.path, added: x.added, deleted: x.deleted, binary: x.binary, isNew: !!x.isNew })), more: l.untracked.length, comments };
  },
  async add(i, a) {
    if (threads) refuse({ why: "Comments are threads of the session.", fix: `Run: orrery command run orrery.thread.add --input '{"file":"src/cart.ts","line":40,"text":"…"}'` });
    const path = String(i.path ?? "").replace(/\\/g, "/").trim();
    // A comment names a file of the repository: never a path out of it.
    if (/^([a-z]:)?\//i.test(path) || path.split("/").includes("..")) refuse({ why: `${path} is not a path inside the repository.`, fix: "Pass a path as review.list gives it." });
    const line = typeof i.line === "number" && i.line >= 1 ? Math.floor(i.line) : undefined;
    const where = line ? `line ${line}` : "";
    const text = typeof i.text === "string" ? i.text : "";
    const bad = commentProblem([a.id, path, where, text], true);
    if (bad) refuse(bad);
    const queue = readQueue();
    const mine = queue[a.id];
    const next = putAgent(queue, a, addPlaceComment(mine?.comments ?? [], path, where, text), mine?.note ?? "");
    saveQueue(next);
    return { queued: next[a.id]?.comments.length ?? 0 };
  },
};

/** Add every action; each removes itself when the view closes. */
export function registerActions() {
  for (const spec of SPECS) {
    const name = spec.id.replace(/^review\./, "");
    cleanup(command(spec, (input: Record<string, unknown>, caller: Caller) => handlers[name](input, sessionOf(caller))));
  }
}
