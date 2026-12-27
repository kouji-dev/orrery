// The panels over the tabs: Start an agent (first run and New agent), Stop and
// Quit, Commands and Keys (decision 0146: first-run, new-agent, close,
// quit, commands, keys).
import { effect, signal } from "nsh";
import { lookName } from "./sdk/ui.js";
import { ask, call, explain, params, post } from "./orrery.js";
import { PLAIN } from "./state.js";
import { onChange } from "./changed.js";
import { LOCAL, active, alive, askFrom, base, cols, current, extCommands, fromNode, hiddenViews, machines, mono, newFolder, newSaved, screen, say, tabs, views, where, type Status, type Tab } from "./state.js";

/** A launcher from an installed extension (decision 0148), or any command. */
export interface Launcher {
  ext: string;
  id: string;
  title: string;
  command: string;
  args: string[];
  install: string | null;
  /** How the node reads its state (decision 0151): `bell`, `osc` or `hooks`. */
  state?: "bell" | "osc" | "hooks" | null;
  /** How it reopens a saved agent's session (decision 0159 §5): `["--resume", "{session}"]`; empty: it cannot. */
  resume?: string[];
  /** The arguments that continue its last conversation in the directory (decision 0167); none: it cannot. */
  continue?: string[];
  /** Its icon in a list with no room for its title: one character, and its brand's colour (`#rrggbb`). */
  glyph?: string | null;
  color?: string | null;
  /** The model ids and effort levels New agent offers, and the arguments a pick adds (`{model}`, `{effort}`). */
  models?: string[];
  model?: string[];
  efforts?: string[];
  effort?: string[];
  /** The keys its prompt takes, by what is asked (decision 0173): Needs you offers Allow and Deny for a permission. */
  answers?: { permission?: { allow: string; deny: string } } | null;
  found: boolean;
}

export function addTab(t: { terminal: string; name: string; command: string; cwd: string; state?: string; ask?: unknown; machine?: string; started?: number }) {
  const status = signal<Status>(fromNode(t.state));
  const machine = t.machine ?? LOCAL;
  // Another machine's frames reach the shell as `<machine>/<terminal>` (machines.rs).
  const id = machine === LOCAL ? t.terminal : `${machine}/${t.terminal}`;
  const tab: Tab = { id, terminal: t.terminal, kind: "agent", name: t.name, command: t.command, cwd: t.cwd, machine, status, ask: signal(status() === "needs-you" ? askFrom(t.ask) : null), gen: signal(0) }
  // Before the tab is listed: what follows the list reads it at once (a kept terminal must not take the front).
  if (typeof t.started === "number") tab.started = t.started;
  tabs.update((list) => [...list, tab]);
  // An agent to show ends the first run's question: one found on another machine arrives after it opened, and
  // the panel has no esc, so it stayed over those agents.
  if (screen() === "start") screen.set(null);
  return tab;
}

/**
 * Opens an agent's tab and answers with its place among the tabs: Orrery's own agent on this computer is drawn
 * natively from a session, not a terminal (plan 53 F2/F3); any other runs in a terminal of the node (on another
 * machine Orrery's does too). `resume`: a saved agent's name and its launcher's `resume`; the host puts the
 * session's id in (`{session}`), the shell never holds it.
 */
export function openAgent(o: {
  launcher: Launcher | null;
  command: string;
  args: string[];
  folder: string;
  machine: string;
  name: string;
  size: { cols: number; rows: number };
  resume?: { saved: string; template: string[] };
  /** The picked model's and effort's arguments (`startModel`'s `picked`), added after `args`, before `resume`'s. */
  picked?: string[];
  /** The model picked, for the tab's line in the rail (this run only: the node does not keep it). */
  model?: string;
}): Promise<number> {
  if (o.launcher && o.launcher.ext === "orrery" && o.launcher.command === "orrery" && o.machine === LOCAL) {
    const tab: Tab = { id: `orrery:${Date.now()}`, terminal: "", kind: "orrery", name: o.name, command: o.command, cwd: o.folder, machine: o.machine, status: signal<Status>("idle"), gen: signal(0) };
    tabs.update((list) => [...list, tab]);
    return Promise.resolve(tabs().length - 1);
  }
  const open: { t: string; [k: string]: unknown } = { t: "terminal.open", command: o.command, args: [...o.args, ...(o.picked ?? [])], cwd: o.folder, cols: o.size.cols, rows: o.size.rows, name: o.name };
  if (o.launcher?.state) open.state = o.launcher.state;
  if (o.resume) Object.assign(open, { saved: o.resume.saved, resume: o.resume.template });
  return ask<{ terminal: string }>(o.machine, open).then((r) => {
    addTab({ terminal: r.terminal, name: o.name, command: o.command, cwd: o.folder, machine: o.machine });
    if (o.model) tabs()[tabs().length - 1].model = o.model;
    return tabs().length - 1;
  });
}

/** Start an agent's state and acts, drawn by the terminal's StartPanel and the desktop's New agent. */
export function startModel(p: { size: () => { cols: number; rows: number }; opened: (i: number) => void }) {
  const launchers = signal<Launcher[] | null>(null);
  const failed = signal<string | null>(null);
  const pick = signal(0);
  const other = signal("");
  // Where (decision 0146 §5): this computer, or a machine added over SSH.
  const on = signal(where());
  where.set(LOCAL);
  // A saved agent (decision 0159 §6): its launcher picked, its folder set; it runs on this computer.
  const saved = newSaved();
  newSaved.set(null);
  if (saved) on.set(LOCAL);
  const remote = () => on() !== LOCAL;
  const folder = signal(saved?.folder ?? newFolder() ?? (remote() ? "" : params.cwd));
  newFolder.set(null);
  const places = () => machines().filter((m) => m.local || m.state === "connected").map((m) => m.name);
  const goTo = (name: string) => {
    on.set(name);
    if (remote() && folder() === params.cwd) folder.set("");
    if (!remote() && folder() === "") folder.set(params.cwd);
    pick.set(0);
  };
  const step = (by: number) => {
    const list = places();
    const i = Math.max(0, list.indexOf(on()));
    goTo(list[(i + by + list.length) % list.length] ?? LOCAL);
  };
  const look = () => {
    launchers.set(null);
    call<Launcher[]>("launchers").then(
      (l) => {
        launchers.set(l);
        const i = saved ? choices().findIndex((c) => c?.id === saved.launcher) : -1;
        if (i >= 0) pick.set(i);
      },
      (e) => failed.set(explain(e)),
    );
  };
  look();
  // Launchers are detected on this computer; on another machine each is offered as is.
  const choices = () => [...(launchers() ?? []).filter((l) => remote() || l.found), null];
  const missing = () => (remote() ? [] : (launchers() ?? []).filter((l) => !l.found));
  // The saved agent's launcher, when it is the one picked.
  const own = () => (saved && choices()[pick()]?.id === saved.launcher && !remote() ? choices()[pick()] : null);
  const resumes = () => !!(saved?.session && own()?.resume?.length);
  /** What stops a saved agent from starting, with what to do. */
  const problem = () => {
    if (!saved || launchers() === null) return null;
    if (!choices().some((c) => c?.id === saved.launcher))
      return `${saved.launcher} has no launcher on this computer: install its extension (ctrl+space e) or its CLI, then Look again`;
    if (saved.missing && folder() === saved.folder) return `${saved.folder} is gone: make the folder again, or type another`;
    return null;
  };
  // Model and effort: "" is the CLI's own default (nothing added). Orrery's own agent here is drawn natively and
  // takes no arguments, so it offers neither. A resumed agent picks again: nothing is saved.
  const model = signal("");
  const effort = signal("");
  const launcher = () => choices()[pick()] ?? null;
  const native = () => launcher()?.ext === "orrery" && launcher()?.command === "orrery" && !remote();
  const models = () => (native() ? [] : (launcher()?.models ?? []));
  const efforts = () => (native() ? [] : (launcher()?.efforts ?? []));
  effect(() => {
    launcher()?.id;
    model.set("");
    effort.set("");
  });
  // `{model}` / `{effort}` replaced inside each argument, as the host replaces `resume`'s `{session}`.
  const fill = (t: string[] | undefined, key: string, v: string) => (v ? (t ?? []).map((a) => a.split(`{${key}}`).join(v)) : []);
  const picked = () => [
    ...(models().includes(model()) ? fill(launcher()?.model, "model", model()) : []),
    ...(efforts().includes(effort()) ? fill(launcher()?.effort, "effort", effort()) : []),
  ];
  const start = () => {
    // Still looking: the list is about to change under the pick, so Enter waits for it.
    if (launchers() === null && !failed()) return;
    if (problem()) return failed.set(problem());
    const chosen = choices()[pick()];
    const parts = chosen ? [chosen.command, ...chosen.args] : other().trim().split(/\s+/).filter(Boolean);
    if (!parts.length) return failed.set("Type the command to run, for example `claude` or `bash`.");
    if (remote() && !folder().trim()) return failed.set(`Type the folder on ${on()} the agent starts in, like /home/me/project.`);
    const [command, ...args] = parts;
    const name = `${chosen ? chosen.id : base(command)} · ${base(folder())}`;
    openAgent({
      launcher: chosen,
      command,
      args,
      folder: folder(),
      machine: on(),
      name,
      size: p.size(),
      resume: resumes() ? { saved: saved!.name, template: own()!.resume! } : undefined,
      picked: chosen ? picked() : [],
      model: chosen && models().includes(model()) ? model() : undefined,
    }).then(p.opened, (e) => failed.set(explain(e)));
  };
  const ready = (m: any) => m.local || m.state === "connected";
  return { launchers, failed, pick, other, on, saved, remote, folder, goTo, step, look, choices, missing, own, resumes, problem, start, ready, model, effort, models, efforts, picked };
}

/** The sessions of Orrery's own agent being ended, by tab: a second close waits for the first's answer. */
const ending = new Map<string, Promise<unknown>>();

/** Ends what a tab runs, its terminal or its session of Orrery's own agent, and resolves once it is over. */
function end(t: Tab): Promise<unknown> {
  if (t.kind !== "orrery") return ask(t.machine, { t: "terminal.close", terminal: t.terminal });
  if (!ending.has(t.id)) ending.set(t.id, call("session.close", { key: t.id, end: true }).finally(() => ending.delete(t.id)));
  return ending.get(t.id)!;
}

const drop = (t: Tab) => {
  // By id: a rename meanwhile made the tab anew.
  const at = tabs().findIndex((x) => x.id === t.id);
  tabs.update((list) => list.filter((x) => x.id !== t.id));
  // The tab shown stays shown: a tab before it moves it left by one; closing the last one shows the one before.
  if (at >= 0 && (at < active() || active() >= tabs().length)) active.set(Math.max(0, active() - 1));
};

/** Ends what `t` runs, then its tab goes; one that could not be ended keeps its tab, to try again, and rejects. */
export async function endTab(t: Tab): Promise<void> {
  await end(t);
  drop(t);
}

/**
 * Closing a tab stops its agent: one that is working, or whose state is not known, asks first (decision 0146 §4).
 * Resolves once the agent is over and its tab gone. A failure is said: a terminal's tab goes all the same, the tab of
 * Orrery's own agent stays, as the only way left to stop it.
 */
export async function closeTab(i: number, confirm: boolean): Promise<void> {
  const t = tabs()[i];
  if (!t) return;
  // `confirm`, not `ask`: `ask` is the node call used below. `running` is a CLI that reports no state: it may be
  // working. A finished (`done`) or idle one closes at once, as the board says.
  if (confirm && t.kind !== "view" && ["running", "working", "needs-you"].includes(t.status())) return screen.set("close");
  if (t.kind === "view") return drop(t);
  await endTab(t).catch((e) => {
    say(`✗ ${t.name} did not stop: ${explain(e)}`);
    if (t.kind !== "orrery") drop(t);
  });
}

/** Stop's answer: close the tab at `index` without asking again. */
export function stopTab(index: number) {
  screen.set(null);
  void closeTab(index, false);
}

/** What is wrong with a name a person typed (the node checks the same), or null. */
export function nameProblem(name: string): string | null {
  const n = name.trim();
  if (!n) return "Type a name: it cannot be empty.";
  if ([...n].length > 80) return "Shorten the name to 80 characters or fewer.";
  if (/[\u0000-\u001f\u007f-\u009f]/.test(n)) return "Type the name on one line, with no tab.";
  if (n.startsWith(PLAIN)) return `Pick another name: one starting "${PLAIN}" marks a plain terminal.`;
  return null;
}

/** Every tab with id `id` takes the node's `name` (`terminal.renamed`, or our own answer); a plain terminal has no tab. */
export function named(id: string, name: string) {
  if (name.startsWith(PLAIN)) return;
  tabs.update((l) => l.map((t) => (t.id === id && t.name !== name ? { ...t, name } : t)));
}

/**
 * Renames an agent's tab on its node, so every client shows the new name and it lasts as long as the agent. Resolves null once renamed; a refusal is said with its fix and resolves with it.
 */
export function renameAgent(tab: Tab, name: string): Promise<string | null> {
  const wanted = name.trim();
  const refuse = (why: string) => {
    say(`✗ ${tab.name}: ${why}`);
    return Promise.resolve(why);
  };
  const why = nameProblem(wanted);
  if (why) return refuse(why);
  if (tab.kind === "view") return refuse("a view's tab takes its name from the view; rename an agent's tab instead.");
  // shortcut: Orrery's own agent has no terminal on the node, so its name lasts until its tab closes.
  if (tab.kind === "orrery") {
    tabs.update((l) => l.map((t) => (t.id === tab.id ? { ...t, name: wanted } : t)));
    return Promise.resolve(null);
  }
  return ask<{ name: string }>(tab.machine, { t: "terminal.rename", terminal: tab.terminal, name: wanted }).then(
    (r) => {
      named(tab.id, r?.name ?? wanted);
      return null;
    },
    (e) => refuse(explain(e)),
  );
}

/** The tab `rename` works on: set before the command opens the panel (the terminal) or the inline field (the desktop). */
export const renaming = signal<Tab | null>(null);

/**
 * A view's `agent.send` (decision 0153): nothing types into an agent until the
 * person says yes, in a panel the app draws. "Always" holds for that extension
 * until the desktop app closes; it is never written anywhere.
 */
type SendAsk = { ext: string; agent: string; text: string; go: () => void; no: () => void };
export const pendingSend = signal<SendAsk | null>(null);
const sendAllowed = new Set<string>();

export function askToSend(s: SendAsk) {
  if (sendAllowed.has(s.ext)) return s.go();
  pendingSend()?.no(); // one question at a time: an older one is declined
  pendingSend.set(s);
  screen.set("send");
}

/** The answer to the pending send: yes (and always, for its extension) or no. */
export function answerSend(yes: boolean, always = false) {
  const ask = pendingSend();
  pendingSend.set(null);
  screen.set(null);
  if (!ask) return;
  if (yes && always) sendAllowed.add(ask.ext);
  if (yes) ask.go();
  else ask.no();
}

/** Quitting closes the screen, not the agents (decision 0146 §4). */
export function quit(ask: boolean) {
  const running = runningAgents();
  notStopped.set([]);
  if (ask && running.length) return screen.set("quit");
  post("quit");
}

/** The agents that keep running when the screen quits. */
export const runningAgents = () => tabs().filter((t) => t.kind !== "view" && alive(t.status()));
/** What "Stop all and quit" could not stop, a line each; empty when the question is asked anew. */
export const notStopped = signal<string[]>([]);
/** Stops every running agent, then quits; one that did not stop keeps the window open, and the question names it. */
export async function stopAllAndQuit() {
  notStopped.set([]);
  // A tab of Orrery's own agent whose start failed too: the node may still be building it.
  const all = tabs().filter((t) => t.kind === "orrery" || (t.kind !== "view" && alive(t.status())));
  const ends = await Promise.allSettled(all.map(end));
  if (ends.every((e) => e.status === "fulfilled")) return post("quit");
  ends.forEach((e, i) => e.status === "fulfilled" && drop(all[i]));
  notStopped.set(ends.flatMap((e, i) => (e.status === "rejected" ? [`${all[i].name} did not stop: ${explain(e.reason)}`] : [])));
  screen.set("quit");
}

/** Every key, and what it does (decision 0146 §3). */
export const KEYS: [string, string, string][] = [
  ["t", "New agent", "new-agent"],
  ["1-9", "Go to that tab", ""],
  ["n / p", "Next and previous tab", ""],
  ["w", "Close the tab", "close"],
  ["e", "Extensions", "extensions"],
  ["m", "Machines", "machines"],
  ["l", "Layout: move the blocks beside the tab", "layout"],
  ["g", "Show or hide the views", "views"],
  ["]", "Next view of the pane", "pane.next"],
  ["[", "Previous view of the pane", "pane.prev"],
  [":", "Commands", "commands"],
  ["?", "Keys", "keys"],
  ["q", "Quit", "quit"],
  [`${params.leader} twice`, `Send ${params.leader} to the agent`, ""],
];

/** A row of Commands or Keys: `leader` means the key comes after the leader; `what` is what `run` is given. */
export type ListEntry = { key: string; title: string; what: string; leader: boolean };
/** Commands: the shell's own, the views Layout mode hid, then extensions' commands. Keys: every key. */
export function listEntries(kind: "commands" | "keys"): ListEntry[] {
  const own = KEYS.filter(([, , what]) => kind === "keys" || what).map(([key, title, what]) => ({ key, title, what, leader: true }));
  if (kind === "keys") return own;
  // Rename, while an agent's tab is shown: it has no key.
  if (current() && current()!.kind !== "view") own.push({ key: "", title: "Rename the agent", what: "rename", leader: false });
  // The screens and acts that have no leader key.
  own.push(
      { key: "", title: "Settings", what: "settings", leader: false },
      { key: "", title: "Welcome", what: "welcome", leader: false },
      { key: "", title: "What's new", what: "whats-new", leader: false },
      { key: "", title: "Stop all agents", what: "pause", leader: false },
      { key: "", title: "Run all paused agents", what: "run-all", leader: false },
      { key: "", title: "Restart service", what: "restart-service", leader: false },
    );
  const theirs = extCommands().map((c) => ({ key: c.ext, title: c.name, what: `ext:${c.key}:${c.name}`, leader: false }));
  // A view Layout mode hid (`[layout] hidden`) comes back from here.
  const hidden = hiddenViews().map((k) => ({ key: "", title: `Show ${views().find((v) => v.key === k)?.title ?? k}`, what: `show:${k}`, leader: false }));
  return [...own, ...hidden, ...theirs];
}

/** A tab as views see it (`@getorrery/app`'s `focused()` and `tabs()`). */
function described(t: Tab) {
  return { terminal: t.id, name: t.name, command: t.command, cwd: t.cwd, machine: t.machine, state: t.status(), kind: t.kind, view: t.viewKey };
}

/**
 * The desktop's sessions (decision 0164 §6): what runs in the focused one (a launcher's id, or null for a shell)
 * and its branch, added to the tab a view is told of. The desktop's shell sets it.
 */
/** `stopped`: the focused pane's session when it has no terminal (a stand-in with its name and folder), so its views read its folder without starting it. */
/** `desk`: the desktop's folders, tabs, panes and sessions as views read them (decision 0184 §4). */
export const focusExtra: { of?: (t: Tab) => { run: string | null; branch: string | null }; stopped?: () => Tab | undefined; desk?: () => unknown } = {};

export function trackFocus() {
  // The desktop: a view's tab (a file being edited) keeps the views on the agent it was opened from, so the
  // Files tree and Changes do not empty when a file takes the centre.
  let agent: Tab | undefined;
  // A tab's status flips often; the views hear the focus only when what they read changed.
  const send = onChange((focus: unknown) => post("focus", focus));
  effect(() => {
    const shown = current();
    if (shown?.kind !== "view") agent = shown;
    else if (agent && !tabs().includes(agent)) {
      // Its session closed: refuse rather than show another session's data (UX A23).
      agent = undefined;
      say("✗ The session this view was opened on is closed: open the view again from a session's tab");
    }
    const t = focusExtra.stopped?.() ?? (shown?.kind === "view" ? (agent ?? shown) : shown);
    const extra = t && t.kind !== "view" ? focusExtra.of?.(t) : undefined;
    send({
      tab: t ? { ...described(t), ...extra } : null,
      tabs: tabs().map(described),
      // What each needs-you asks, in the CLI's words: a notification's body (decision 0173 §7); the views never see it.
      asks: Object.fromEntries(tabs().flatMap((x) => (x.ask?.()?.text ? [[x.id, x.ask!()!.text]] : []))),
      // What a view's `machines()` answers.
      machines: machines(),
      // `look`: the desktop's light or dark; a view is loaded with it, and again when it changes.
      theme: { colour: !mono, look: lookName() },
      // The panes (decision 0184 §4).
      ...(focusExtra.desk ? { desk: focusExtra.desk() } : {}),
    });
  });
}
