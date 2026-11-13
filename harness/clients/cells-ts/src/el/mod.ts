/**
 * Every element of the design, as a view model and a function drawing it —
 * port of `el/mod.rs`.
 *
 * A view model is plain JSON (snake_case, the same fields and defaults as the
 * crate's serde structs), so the same props drive the Rust crate, this port
 * and the fixtures under `harness/clients/conformance/design/props/`.
 */

import { type Item, flowItems, soft } from "../cells";
import * as agent from "./agent";
import { type Block, blocks } from "./block";
import * as chrome from "./chrome";
import * as content from "./content";
import * as extensions from "./extensions";
import * as context from "./context";
import * as feedback from "./feedback";
import { out } from "./helpers";
import * as input from "./input";
import * as sessions from "./sessions";

export { stateClass } from "./chrome";

/** Every element id, in the design's order. */
export const ELEMENTS: readonly string[] = [
  // List 1 · chrome
  "banner", "thread", "message", "status", "fold", "dock", "consent", "input", "slash", "queue", "footer",
  // List 1 · content
  "text", "markdown", "table", "tree", "diff", "progress", "stream", "task", "question", "form", "stack", "list",
  "button", "command", "collapsible", "custom",
  // List 2 · input & navigation
  "mention", "attach", "palette", "search", "help", "vim", "actions", "rewind",
  // List 2 · agent work & control
  "mode", "plan", "todos", "editapprove", "toolcard", "bg", "steer",
  // List 2 · context, cost & model
  "ctxmeter", "context", "cost", "models", "compact",
  // List 2 · sessions & setup
  "resume", "tree2", "oauth", "mcp", "skills", "trust", "firstrun", "theme",
  // List 2 · system feedback
  "toast", "retry", "update", "git", "statusline", "exit", "notify",
];

/** An element's props did not match its view model, or the id is unknown. */
export class BadProps extends Error {
  constructor(
    readonly id: string,
    readonly reason: string,
  ) {
    super(`props for \`${id}\` do not fit its view model: ${reason}`);
    this.name = "BadProps";
  }
}

type El = (p: any, w: number, m: boolean) => Item[];

const REGISTRY: Record<string, El> = {
  banner: chrome.banner,
  thread: chrome.thread,
  message: chrome.message,
  status: chrome.status,
  fold: chrome.fold,
  dock: chrome.dock,
  consent: chrome.consent,
  input: chrome.input,
  slash: chrome.slash,
  queue: chrome.queue,
  footer: chrome.footer,
  text: content.text,
  markdown: content.markdown,
  table: content.table,
  tree: content.tree,
  diff: content.diff,
  progress: content.progress,
  stream: content.stream,
  task: content.task,
  question: content.question,
  form: content.form,
  stack: content.stack,
  list: content.list,
  button: content.button,
  command: content.command,
  collapsible: content.collapsible,
  custom: content.custom,
  mention: input.mention,
  attach: input.attach,
  palette: input.palette,
  search: input.search,
  help: input.help,
  vim: chrome.input,
  actions: input.actions,
  rewind: input.rewind,
  mode: agent.mode,
  plan: agent.plan,
  todos: agent.todos,
  editapprove: agent.editApproval,
  toolcard: agent.toolcard,
  bg: agent.background,
  steer: agent.steer,
  ctxmeter: context.ctxmeter,
  context: context.context,
  cost: context.cost,
  models: context.models,
  compact: context.compaction,
  resume: sessions.resume,
  tree2: sessions.sessionTree,
  oauth: sessions.oauth,
  mcp: sessions.mcp,
  skills: sessions.skills,
  trust: sessions.trust,
  firstrun: sessions.welcome,
  theme: sessions.theme,
  toast: feedback.toast,
  retry: feedback.retry,
  update: feedback.update,
  git: feedback.git,
  statusline: feedback.statusline,
  exit: feedback.exit,
  notify: feedback.notify,
  // Host chrome from decision 0027, which the design sheet does not draw (so
  // not in `ELEMENTS`): the background tasks, `/tasks`.
  tasks: agent.tasks,
  // A view per agent (decision 0031 §4): an agent's thread, or a process's log, over the whole thread area.
  agentview: agent.agentView,
  // `/extensions` (plan 39 T3.5): the extensions and their processes, live.
  extensions: extensions.extensions,
  blocks: (p: { blocks: Block[] }, w, m) => out(blocks(p.blocks, w, m)),
};

/**
 * A `null` object member is the member absent, as the Rust crate reads it:
 * every defaulted field takes its default rather than failing on `null`.
 * Nulls in arrays stay. Returns a copy; the host's props are not changed.
 */
export function dropNulls(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(dropNulls);
  if (v === null || typeof v !== "object") return v;
  const o: Record<string, unknown> = {};
  for (const [k, x] of Object.entries(v)) if (x !== null) o[k] = dropNulls(x);
  return o;
}

/**
 * Draw element `id` from its props at `w` columns, in mono when `m`.
 *
 * @throws {BadProps} when the id is unknown or the props are not an object.
 */
export function render(id: string, props: unknown, w: number, m: boolean): Item[] {
  const f = Object.prototype.hasOwnProperty.call(REGISTRY, id) ? REGISTRY[id] : undefined;
  if (f === undefined) throw new BadProps(id, "no such element");
  if (props === null || typeof props !== "object" || Array.isArray(props)) throw new BadProps(id, "expected an object");
  let items: Item[];
  try {
    const p = dropNulls(props);
    items = soft(() => f(p, w, m));
  } catch (e) {
    if (e instanceof BadProps) throw e;
    throw new BadProps(id, e instanceof Error ? e.message : String(e));
  }
  return flowItems(items, w);
}

export { agent, chrome, content, context, extensions, feedback, input, sessions };
export { type Block, blocks } from "./block";
export * as markdown from "./markdown";
export * as highlight from "./highlight";
export { arrow, errLines, flag, hl, ov, panelHead, warnLines } from "./helpers";
