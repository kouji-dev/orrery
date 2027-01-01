// What an agent can ask of Search with `orrery command run search.<id>` (decision 0186, audit B24): run a search in a
// session's folder and get the matches, or open one in the Files extension at its line. The descriptors are data
// here; `orrery.toml` repeats them (`toToml`; test/actions.test.ts keeps the two equal). Registered by the panel's
// entry, which the terminal and the desktop both load, so a call to a closed view loads it.

import { agents, command, focused, type Caller } from "@getorrery/app";
import { cleanup } from "@getorrery/app/ui";
import { openMatch, safe, search, type Options } from "./search";

type FieldType = "string" | "number" | "boolean" | "object" | "array";
type Field = FieldType | { type: FieldType; description?: string; optional?: boolean };
export interface Spec {
  id: string;
  title: string;
  description: string;
  input?: Record<string, Field>;
  returns?: Record<string, Field>;
  exposed: true;
}

const CALL = " Acts on the folder of the session that runs it, else the focused session's.";
const flag = (description: string): Field => ({ type: "boolean", description, optional: true });

export const SPECS: Spec[] = [
  {
    id: "search.find",
    title: "Search: find a text",
    description: "Finds a text in every file of the folder with ripgrep, else git grep, and returns each matching line (at most 500). Only reads." + CALL,
    input: {
      query: { type: "string", description: "The text to find; a regular expression when regex is true." },
      caseSensitive: flag("Match case; off by default."),
      wholeWord: flag("Match whole words only."),
      regex: flag("Read query as a regular expression."),
      include: { type: "string", description: "Globs of the files to search, separated by commas (*.ts, src/**).", optional: true },
      exclude: { type: "string", description: "Globs of the files to leave out, separated by commas.", optional: true },
    },
    returns: {
      tool: { type: "string", description: "rg or git grep." },
      matches: { type: "array", description: "Objects { path, line, text }; path is from the folder searched, line from 1." },
      capped: { type: "boolean", description: "More matched than were returned: narrow the search." },
    },
    exposed: true,
  },
  {
    id: "search.open",
    title: "Search: open a result",
    description: "Opens a file of the folder in the Files extension at a line, for the person to look at. Refused when Files is not installed or is closed." + CALL,
    input: {
      path: { type: "string", description: "A path as search.find returns it, from the folder searched." },
      line: { type: "number", description: "The line to show, from 1.", optional: true },
    },
    returns: { opened: "boolean" },
    exposed: true,
  },
];

/** Refuse the call: what is wrong, then what to do, in one message the caller reads. */
function refuse(p: { why: string; fix: string }): never {
  throw new Error(`${p.why} ${p.fix}`.trim());
}

/** The folder of the session that asked (its terminal id), else of the focused one; as Changes' actions. */
function dirOf(caller: Caller): string {
  const id = caller.session;
  const a = id ? agents().find((x) => x.id === id) : focused();
  if (!a) refuse(id ? { why: `Session ${id} is not open in the app.`, fix: "Run it from a terminal of a session the window shows." } : { why: "No session is focused.", fix: "Focus a session in the app, then run it again." });
  // `exec` runs on the focused agent's machine: a folder of another machine's session would be searched on the wrong one.
  if (id && focused() && focused()!.machine !== a.machine) {
    refuse({ why: `Session ${id} runs on ${a.machine}, but the search runs on the focused session's machine (${focused()!.machine}).`, fix: `Focus a session on ${a.machine}, or open this tab again from it, then run it again.` });
  }
  return a.cwd;
}

const handlers: Record<string, (input: Record<string, unknown>, dir: string) => Promise<Record<string, unknown>>> = {
  async find(i, dir) {
    const q = String(i.query ?? "");
    if (!q.trim()) refuse({ why: "`query` is empty.", fix: "Pass the text to find." });
    const o: Options = { caseSensitive: !!i.caseSensitive, wholeWord: !!i.wholeWord, regex: !!i.regex, include: i.include as string | undefined, exclude: i.exclude as string | undefined };
    const f = await search(dir, q, o);
    if (!f.ok) refuse(f);
    return { tool: f.tool, matches: f.matches, capped: f.capped };
  },
  async open(i, dir) {
    const path = String(i.path ?? "");
    if (!path.trim() || !safe(path)) refuse({ why: `${path || "An empty path"} is not a path inside the folder searched.`, fix: "Pass a path as search.find returns it." });
    const line = typeof i.line === "number" && i.line >= 1 ? Math.floor(i.line) : 1;
    const why = await openMatch(dir, { path, line, text: "" });
    if (why) refuse({ why, fix: "" });
    return { opened: true };
  },
};

/** Add every action; each removes itself when the view closes. */
export function registerActions() {
  for (const spec of SPECS) {
    const name = spec.id.replace(/^search\./, "");
    cleanup(command(spec, (input: Record<string, unknown>, caller: Caller) => handlers[name](input, dirOf(caller))));
  }
}

const q = (s: string) => JSON.stringify(s);
const inline = (f: Field) => {
  if (typeof f === "string") return q(f);
  const parts = [`type = ${q(f.type)}`];
  if (f.description !== undefined) parts.push(`description = ${q(f.description)}`);
  if (f.optional) parts.push("optional = true");
  return `{ ${parts.join(", ")} }`;
};

/** The manifest's text for every action: paste it, or let the test compare it. */
export function toToml(specs: Spec[] = SPECS): string {
  return specs
    .map((s) => {
      const id = s.id.replace(/^search\./, "");
      const out = [`[action.${id}]`, `title       = ${q(s.title)}`, `description = ${q(s.description)}`, "exposed     = true"];
      for (const [k, t] of [["input", s.input], ["returns", s.returns]] as const) {
        if (!t) continue;
        out.push("", `[action.${id}.${k}]`, ...Object.entries(t).map(([n, f]) => `${n} = ${inline(f)}`));
      }
      return out.join("\n");
    })
    .join("\n\n");
}
