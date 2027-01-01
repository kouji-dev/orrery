// What an agent can ask of Worktrees with `orrery command run worktrees.<id>` (decision 0186, exposed by 0188; audit
// B24): list the worktrees of the asking session's repository, or open New agent in one for the person to start an
// agent there. Nothing destructive (delete, prune, lock) is exposed: those stay the person's, in the view.
// `orrery.toml` repeats the descriptors (`toToml`; test/actions.test.ts keeps the two equal). Registered by the
// panel's entry (`panel.tsx`), which the terminal and the desktop both load.

import { agents, command, focused, type Action, type ActionField, type Caller } from "@getorrery/app";
import { cleanup } from "@getorrery/app/ui";
import { loadWorktrees, newAgentIn, samePath, type Worktree } from "./worktrees";

const CALL = " Acts on the repository of the session that runs it, else the focused session's.";

export const SPECS: (Action & { exposed: true })[] = [
  {
    id: "worktrees.list",
    title: "Worktrees: list worktrees",
    description: "Lists the worktrees of the repository, the main one first, with each one's folder, branch and state. Only reads." + CALL,
    returns: { worktrees: { type: "array", description: "Objects { path, branch, head, main, locked, prunable, bare }; branch is empty when detached." } },
    exposed: true,
  },
  {
    id: "worktrees.open",
    title: "Worktrees: open New agent in one",
    description: "Opens New agent with a worktree's folder filled in; starting the agent stays the person's act." + CALL,
    input: { path: { type: "string", description: "A worktree's folder, as worktrees.list gives it." } },
    returns: { opened: "boolean" },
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
      const name = s.id.replace(/^worktrees\./, "");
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

/** The folder of the session that asked (its terminal id), else of the focused one; as Search's actions. */
function folderOf(caller: Caller): string {
  const id = caller.session;
  const a = id ? agents().find((x) => x.id === id) : focused();
  if (!a) refuse(id ? { why: `Session ${id} is not open in the app.`, fix: "Run it from a terminal of a session the window shows." } : { why: "No session is focused.", fix: "Focus a session in the app, then run it again." });
  // `exec` runs on the focused agent's machine: another machine's repository would be read on the wrong one.
  const f = focused();
  if (id && f && f.machine !== a.machine) {
    refuse({ why: `Session ${id} runs on ${a.machine}, but git runs on the focused session's machine (${f.machine}).`, fix: `Focus a session on ${a.machine}, or open this tab again from it, then run it again.` });
  }
  return a.cwd;
}

async function listed(dir: string): Promise<Worktree[]> {
  const l = await loadWorktrees(dir);
  if (!l.ok) refuse(l);
  return l.worktrees;
}

const handlers: Record<string, (input: Record<string, unknown>, dir: string) => Promise<unknown>> = {
  async list(_i, dir) {
    const ws = await listed(dir);
    return { worktrees: ws.map((w, i) => ({ path: w.path, branch: w.branch, head: w.head, main: i === 0, locked: w.locked, prunable: w.prunable, bare: w.bare })) };
  },
  async open(i, dir) {
    const path = String(i.path ?? "");
    // Only a folder git lists: an agent cannot hand New agent any folder through this action.
    const w = (await listed(dir)).find((x) => samePath(x.path, path));
    if (!w) refuse({ why: `${path || "An empty path"} is not a worktree of this repository.`, fix: "Pass a path worktrees.list gives." });
    if (w.bare || w.prunable) refuse({ why: `${w.path} ${w.bare ? "is a bare repository" : "is gone from the disk"}.`, fix: "Pick another worktree." });
    const r = await newAgentIn(w.path);
    if (!r.ok) refuse(r);
    return { opened: true };
  },
};

/** Add every action; each removes itself when the view closes. */
export function registerActions() {
  for (const spec of SPECS) {
    const name = spec.id.replace(/^worktrees\./, "");
    cleanup(command(spec, (input: Record<string, unknown>, caller: Caller) => handlers[name](input, folderOf(caller))));
  }
}
