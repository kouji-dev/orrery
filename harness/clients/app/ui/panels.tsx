// The panels over the tabs: Start an agent (first run and New agent), Stop and
// Quit, Commands and Keys (decision 0146: first-run, new-agent, close,
// quit, commands, keys).
import { batch, effect, signal } from "nsh";
import { lookName } from "./sdk/ui.js";
import { ask, call, explain, params, post, refusal } from "./orrery.js";
import { asText } from "./sgr.js";
import { forProgram } from "./terminal.js";
import { PLAIN } from "./state.js";
import { onChange } from "./changed.js";
import { LOCAL, active, alive, askFrom, base, cols, current, extCommands, followed, fromNode, hiddenViews, machines, mono, newFolder, newSaved, screen, say, tabs, views, where, type Status, type Tab } from "./state.js";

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
  /** The variables its CLI is started with (decision 0205). */
  env?: Record<string, string>;
  /** Declared by an extension of the repository, not one the person installed: only the person's own press starts it. */
  workspace?: boolean;
  /** It can have several accounts, each a folder; `usual` is where the one of today is. None: one account.
   * `unsure`: the variable that would have named another one, taken out as the app was opened from a session on an added account.
   * `key`: its sign-in does not move with the folder, so each added account says where the key in `variable` comes from. */
  account?: { usual: string; unsure?: string; key?: { variable: string; example?: string } } | null;
  /** It says how to ask it for a text (decision 0213): it can describe folders and sessions. Never on a repository's. */
  asks?: true;
  found: boolean;
}

export function addTab(t: { terminal: string; name: string; command: string; cwd: string; state?: string; ask?: unknown; machine?: string; started?: number; account?: string | null }) {
  const status = signal<Status>(fromNode(t.state));
  const machine = t.machine ?? LOCAL;
  // Another machine's frames reach the shell as `<machine>/<terminal>` (machines.rs).
  const id = machine === LOCAL ? t.terminal : `${machine}/${t.terminal}`;
  const tab: Tab = { id, terminal: t.terminal, kind: "agent", name: t.name, command: t.command, cwd: t.cwd, machine, status, ask: signal(status() === "needs-you" ? askFrom(t.ask) : null), takesPaste: signal(false), title: signal(""), gen: signal(0) }
  // Before the tab is listed: what follows the list reads it at once (a kept terminal must not take the front).
  if (typeof t.started === "number") tab.started = t.started;
  if (t.account) tab.account = t.account;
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
  /** The model and effort picked, for the tab's line in the rail and its pane's header (this run only: the node keeps neither). */
  model?: string;
  effort?: string;
  /** An added account, by its name: the host puts its folder in. None: the usual one, and the message is as it always was. */
  account?: string;
}): Promise<number> {
  if (nativeAgent(o.launcher, o.machine)) {
    const tab: Tab = { id: `orrery:${Date.now()}`, terminal: "", kind: "orrery", name: o.name, command: o.command, cwd: o.folder, machine: o.machine, status: signal<Status>("idle"), gen: signal(0) };
    tabs.update((list) => [...list, tab]);
    return Promise.resolve(tabs().length - 1);
  }
  const open: { t: string; [k: string]: unknown } = { t: "terminal.open", command: o.command, args: [...o.args, ...(o.picked ?? [])], cwd: o.folder, cols: o.size.cols, rows: o.size.rows, name: o.name };
  if (o.launcher?.state) open.state = o.launcher.state;
  if (Object.keys(o.launcher?.env ?? {}).length) open.env = o.launcher!.env;
  if (o.resume) Object.assign(open, { saved: o.resume.saved, resume: o.resume.template });
  if (o.account && o.launcher) Object.assign(open, { launcher: o.launcher.id, account: o.account });
  return ask<{ terminal: string; started?: number; without?: string[] }>(o.machine, open).then((r) => {
    const { id } = addTab({ terminal: r.terminal, name: o.name, command: o.command, cwd: o.folder, machine: o.machine, started: r.started, account: o.account });
    if (r.without?.length) tabs()[tabs().length - 1].without = r.without;
    // Another machine's older node says it in its list only: known, a cut link keeps the tab (`sameTerminal`).
    if (r.started === undefined && o.machine !== LOCAL)
      ask<{ terminals?: { terminal: string; started?: number }[] }>(o.machine, { t: "terminal.list" }).then(
        (l) => {
          const tab = tabs().find((t) => t.id === id);
          if (tab) tab.started = l?.terminals?.find((t) => t.terminal === r.terminal)?.started;
        },
        () => undefined,
      );
    if (o.model) tabs()[tabs().length - 1].model = o.model;
    if (o.effort) tabs()[tabs().length - 1].effort = o.effort;
    return tabs().length - 1;
  });
}

/** Orrery's own agent on this computer: drawn natively from a session, so it takes no arguments and offers no model or effort. */
export const nativeAgent = (l: Launcher | null | undefined, machine: string): boolean => !!l && l.ext === "orrery" && l.command === "orrery" && machine === LOCAL;
/** The models and the efforts a launcher offers on `machine`. */
export const modelsOf = (l: Launcher | null | undefined, machine: string): string[] => (nativeAgent(l, machine) ? [] : (l?.models ?? []));
export const effortsOf = (l: Launcher | null | undefined, machine: string): string[] => (nativeAgent(l, machine) ? [] : (l?.efforts ?? []));
/**
 * The arguments a picked model and effort add to `l`'s command: `{model}` / `{effort}` replaced inside each argument of
 * its templates, as the host replaces `resume`'s `{session}`. A value `l` does not list adds nothing: only a listed
 * value ever reaches a command line, whoever picked it (the dialog, `[new-session]`, `orrery.session.create`).
 */
export function pickedArgs(l: Launcher | null | undefined, model: string, effort: string, machine: string = LOCAL): string[] {
  const fill = (t: string[] | undefined, key: string, v: string) => (t ?? []).map((a) => a.split(`{${key}}`).join(v));
  return [...(model && modelsOf(l, machine).includes(model) ? fill(l?.model, "model", model) : []), ...(effort && effortsOf(l, machine).includes(effort) ? fill(l?.effort, "effort", effort) : [])];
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
  const models = () => modelsOf(launcher(), on());
  const efforts = () => effortsOf(launcher(), on());
  effect(() => {
    launcher()?.id;
    model.set("");
    effort.set("");
  });
  const picked = () => pickedArgs(launcher(), model(), effort(), on());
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
      effort: chosen && efforts().includes(effort()) ? effort() : undefined,
    }).then(p.opened, (e) => failed.set(explain(e)));
  };
  const ready = (m: any) => m.local || m.state === "connected";
  return { launchers, failed, pick, other, on, saved, remote, folder, goTo, step, look, choices, missing, own, resumes, problem, start, ready, model, effort, models, efforts, picked };
}

/** What is being ended, by tab: a second close (a Delete while its Stop goes on) waits for the first's answer. */
const ending = new Map<string, Promise<unknown>>();

/** A program a stop left running, as the node names it (`terminal.close` with `tree`): `why` is `running`, `window`, `refused` or `stayed`. */
export interface Left {
  pid: number;
  name: string;
  why: string;
}
/** The answer to a close with `tree`, as it came: `left` is null when the node could not read the programs, absent from an older node; `more`: how many it did not name. */
type Closed = { left?: Left[] | null; more?: number } | null;
export type StopLeft = { tab: Tab; left: Left[] | null; more?: number };
/** What the stops of one moment left, those that left nothing too (Stop all is told once): the desktop says it. An older node names nothing, and its stop is not in the list. */
export const afterStop: { left?: (stops: StopLeft[]) => void } = {};
/** The longest a stop that is over waits for the others of its moment. */
const TOGETHER_MS = 5000;
let moment: { stops: Promise<void>[]; over: StopLeft[] } | null = null;
/** Adds a stop to those asked in the same turn of the loop, and tells them together: once all are over, or those that are every `TOGETHER_MS`. */
function together(tab: Tab, closed: Promise<Closed>) {
  if (!moment) {
    const { stops, over } = (moment = { stops: [], over: [] });
    const tell = () => over.length && afterStop.left?.(over.splice(0));
    void Promise.resolve().then(async () => {
      moment = null;
      let all = false;
      const tick = () => setTimeout(() => all || (tell(), tick()), TOGETHER_MS);
      tick();
      await Promise.all(stops);
      all = true;
      tell();
    });
  }
  const { stops, over } = moment;
  stops.push(closed.then((r) => void (r && (r.left === null || Array.isArray(r.left)) && over.push({ tab, left: r.left, more: r.more })), () => undefined));
}

/**
 * Ends what a tab runs, its terminal or its session of Orrery's own agent, and resolves once it is over. `tree`: what
 * the program started ends with it, and what still runs is named (`afterStop`). That is a stop, so it holds while the
 * program runs; for one that ended by itself only a delete asks for it.
 */
function end(t: Tab, tree = alive(t.status())): Promise<unknown> {
  if (!ending.has(t.id)) {
    const close = () => ask<Closed>(t.machine, { t: "terminal.close", terminal: t.terminal, ...(tree ? { tree } : {}) });
    const closed = t.kind === "orrery" ? call<Closed>("session.close", { key: t.id, end: true }) : close();
    if (tree && t.kind !== "orrery") together(t, closed);
    ending.set(t.id, closed.finally(() => ending.delete(t.id)));
  }
  return ending.get(t.id)!;
}

/** Takes `t` out of the window and asks its node nothing. */
export const drop = (t: Tab) => {
  // By id: a rename meanwhile made the tab anew.
  const at = tabs().findIndex((x) => x.id === t.id);
  // At once: between the two, another tab would look like the one the person went to, and take the front.
  batch(() => {
    tabs.update((list) => list.filter((x) => x.id !== t.id));
    // The tab shown stays shown: a tab before it moves it left by one; closing the last one shows the one before.
    if (at >= 0 && (at < active() || active() >= tabs().length)) active.set(Math.max(0, active() - 1));
  });
};

/** Ends what `t` runs, then its tab goes; one that could not be ended keeps its tab, to try again, and rejects. `tree`: `end`'s. */
export async function endTab(t: Tab, tree?: boolean): Promise<void> {
  await end(t, tree);
  drop(t);
}

/**
 * Closing a tab stops its agent: one that is working, or whose state is not known, asks first (decision 0146 §4).
 * Resolves once the agent is over and its tab gone. A failure is said: a terminal's tab goes all the same, the tab of
 * Orrery's own agent stays, as the only way left to stop it. `tree`: `end`'s.
 */
export async function closeTab(i: number, confirm: boolean, tree?: boolean): Promise<void> {
  const t = tabs()[i];
  if (!t) return;
  // `confirm`, not `ask`: `ask` is the node call used below. `running` is a CLI that reports no state: it may be
  // working. A finished (`done`) or idle one closes at once, as the board says.
  if (confirm && t.kind !== "view" && ["running", "working", "needs-you"].includes(t.status())) return screen.set("close");
  if (t.kind === "view") return drop(t);
  await endTab(t, tree).catch((e) => {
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
 * The Send question (decision 0153): nothing types into an agent until the
 * person says yes, in a panel the app draws. "Always" holds for that extension
 * until the desktop app closes; it is never written anywhere.
 */
type SendAsk = {
  ext: string;
  agent: string;
  /** As it will be sent, a line break where it has one; its start only, with a note, when it is very long. */
  text: string;
  /** What to know before pressing Send; with one there is no "Always" and no key sends. */
  notes: string[];
  /** When it was shown, Unix ms. */
  since: number;
  go: () => void;
  no: (declined: boolean) => void;
  own?: OwnSend;
};
/**
 * The app's own send, pressed by the person (Comments): its question's title, its line over the text and one under it.
 * It has no "Always" and never goes by one. `same` is asked right before the text is typed: false, and it is not
 * (`changed`), for whoever sent it to ask again with the new text.
 */
export interface OwnSend {
  title: string;
  says: string;
  after?: string;
  same: () => Promise<boolean>;
}
/** How Orrery's own agent takes a text, by its tab's id: a turn, it has no terminal (`catalog/index.tsx` registers it). Answers once its node did. */
export const turns = new Map<string, (text: string) => Promise<unknown>>();
export const pendingSend = signal<SendAsk | null>(null);
const sendAllowed = new Set<string>();
/** `declined`: the person said no; else it could not be sent, and the caller still has its text. */
export type Sent = { ok: true } | { ok: false; declined?: true; changed?: true; refused: { why: string; fix: string } };
/** The most of a text the question draws. */
const SHOWN = { chars: 20_000, lines: 2_000 };
/** Empty lines enough to push what follows out of sight. */
const GAP = /(?:\r[ \t]*){12}/;
/** A question answers to nothing pressed sooner: a click or a key already under way was meant for what was there before. */
const SETTLE_MS = 500;
/** A yes pressed sooner than that after its question showed (`since`, Unix ms) does not count: the Send question's, and a confirm question's that a caller asked or that waited behind another. */
export const tooSoon = (since: number | undefined): boolean => since !== undefined && Date.now() - since < SETTLE_MS;
/** Characters that show as nothing or turn the text around: what is read is not what is seen. Emoji joiners and the marks of right-to-left text stay out of it. */
const HIDDEN = /[\u00ad\u061c\u115f\u1160\u180e\u200b\u202a-\u202e\u2060-\u2069\u3164\ufeff\u{e0000}-\u{e007f}\u{e0100}-\u{e01ef}]/u;

/**
 * Text plus Enter for `t`'s program, the only way it is sent: cleaned (`asText`), after the person's yes, and never
 * while its agent asks something: the node checks that as it writes. `first`: a new session's first prompt.
 *
 * `first: "created"` (proposed decision 0209): the first prompt of a session an action has just created, in a folder
 * its agent's CLI already knows (`orrery.session.create`, never with a new worktree). It alone may be sent with no
 * question, and only when all of this holds; in every other case the question opens, as for `first: true`:
 * the program has said it takes pasted text; it does not wait for an answer, and the node's guard agrees as it writes;
 * nothing about the text is worth a look (no hidden character, no control character taken out, nothing cut or pushed
 * out of sight). The one who creates it adds its own conditions before it passes "created" (`session-actions.ts`).
 * `o.asked` is called when the question opens: whoever sent it need not wait for the press. `o.stopped`: the send
 * was taken back (the person's Undo of the create); read each time before anything is written, it refuses.
 * `o.own`: the app's own send (`OwnSend`).
 */
export function sendText(ext: string, t: Tab, raw: string, done: (r: Sent) => void, first: boolean | "created" = false, o: { asked?: () => void; stopped?: () => boolean; own?: OwnSend } = {}) {
  const no = (why: string, fix: string) => done({ ok: false, refused: { why, fix } });
  const cleaned = asText(raw);
  // Counted from the end: a pattern looks at every run of line breaks again and again.
  let end = cleaned.length;
  while (cleaned[end - 1] === "\r") end--;
  const text = cleaned.slice(0, end);
  const lines = text.includes("\r");
  const turn = turns.get(t.id);
  const paste = () => !!turn || !!t.takesPaste?.();
  // By its state, which a rename keeps: on an older node another terminal can have the id of one that is gone.
  const gone = () => t.status() === "exited" || !tabs().some((x) => x.status === t.status);
  /** Why it cannot be sent now, said; what the tab shows is checked too, for a node that does not know the guard. */
  const cannot = () => {
    if (o.stopped?.()) no(`${t.name} was taken back`, "nothing to do");
    else if (gone()) no(`${t.name} has stopped`, "start it again, then send");
    else if (t.ask?.()?.kind === "permission") no(`${t.name} is asking you something`, "answer it in its tab, then send again");
    else if (lines && !paste()) no(`${t.name} takes no paste of several lines: each line would be entered by itself`, "send one line, or paste it there yourself");
    else return false;
    return true;
  };
  const send = (guard: "asking" | "asked") => {
    if (cannot()) return;
    // Without paste mode a tab is a key: a shell completes on it.
    const typed = paste() ? forProgram({ paste: true }, text, true) : text.replace(/\t/g, " ");
    (turn ? turn(text.replace(/\r/g, "\n")) : call("terminalSend", { machine: t.machine, terminal: t.terminal, text: `${typed}\r`, guard })).then(
      () => done({ ok: true }),
      (e) => {
        const { code } = refusal(e);
        if (code === "asking") no(`${t.name} is asking you something`, "answer it in its tab, then send again");
        // A created session's prompt was on its way with no question, so a screen may be open: never a question over it.
        else if (code === "may_be_asking") first === "created" && screen() ? no(`${t.name} may be asking something, and another screen was open`, "look at its tab, then write it there yourself") : show(true);
        else no(`it was not confirmed as sent: ${explain(e)}`, `look at ${t.name} before you send it again`);
      },
    );
  };
  let shown = text.slice(0, SHOWN.chars).replace(/\r/g, "\n");
  if (shown.length > SHOWN.lines) shown = shown.split("\n").slice(0, SHOWN.lines).join("\n");
  /** What to know about the text and where it goes, whatever the program's state. */
  const looks = () => [
    ...(focusExtra.shell?.(t) ? ["This is a shell: it runs the text as a command."] : []),
    ...(HIDDEN.test(text) ? ["This text has hidden characters: it may read differently from what you see."] : []),
    ...(GAP.test(text) ? ["There is more text below the empty lines: scroll down."] : []),
    ...(shown.length < text.length ? [`Only its start is shown: ${text.length - shown.length} more characters would be sent.`] : []),
  ];
  /** A created session's first prompt goes with no question: see above. A control character taken out is a look too. */
  const unasked = () => first === "created" && paste() && t.status() !== "needs-you" && !looks().length && cleaned.length === raw.split("\r\n").join("\n").length;
  const show = (may: boolean) => {
    const notes = [
      ...(may ? [`${t.name} says it needs you. If it is asking something, this and Enter would answer it: look first.`] : []),
      ...(first && !may ? [`${t.name} just started. If it is asking something, such as whether to trust the folder, this and Enter would answer it: look first.`] : []),
      ...looks(),
    ];
    const guard = may ? "asked" : "asking";
    if (!o.own && !notes.length && sendAllowed.has(ext)) return send(guard);
    // One question at a time, and never another in its place: a press meant for it would answer the new one.
    if (pendingSend()) return no("another text waits for your answer", "answer that question, then send again");
    o.asked?.();
    pendingSend.set({
      ext,
      agent: t.name,
      text: shown,
      notes,
      since: Date.now(),
      own: o.own,
      go: () =>
        o.own
          ? void o.own.same().then(
              (same) => (same ? send(guard) : done({ ok: false, changed: true, refused: { why: "it changed while the question was open", fix: "read it again, then send" } })),
              (e) => no(`it could not be read again: ${explain(e)}`, "send it again"),
            )
          : send(guard),
      no: (declined) =>
        declined
          ? done({ ok: false, declined, refused: { why: "the person declined to send it", fix: "nothing to fix: ask again when they want it sent" } })
          : no("its question was closed by another screen", "send it again"),
    });
    screen.set("send");
  };
  // A turn answers no question: Orrery's own agent takes it after the one it asks.
  const ask = () => cannot() || show(!turn && t.status() === "needs-you");
  if (!text.trim()) return no("there is no text to send", "write it, then send again");
  if (!first) return ask();
  // A new session's program needs a moment: before it takes a paste there is nothing to look at, and what is typed
  // would wait for whatever it draws first.
  // shortcut: asked every 100 ms, 10 s at most. Upgrade when the program says it is ready.
  // Never over a screen opened meanwhile: what is typed in it would be lost.
  const ready = (left: number) => {
    // No question, so no screen is waited for. The node's guard has the last word: "may be asking" opens the question.
    if (unasked()) return void (cannot() || send("asking"));
    if (gone() || (paste() && !screen())) return void ask();
    if (left) return void setTimeout(() => ready(left - 1), 100);
    if (screen()) no("another screen was open when it was ready", "paste it there yourself");
    else ask();
  };
  ready(100);
}

/** The answer to the pending send: yes (and always, for its extension) or no. */
export function answerSend(yes: boolean, always = false) {
  const ask = pendingSend();
  if (yes && ask && tooSoon(ask.since)) return;
  pendingSend.set(null);
  screen.set(null);
  if (!ask) return;
  if (yes && always && !ask.own && !ask.notes.length) sendAllowed.add(ask.ext);
  if (yes) ask.go();
  else ask.no(true);
}

/** The question's screen went away with no answer (another took its place): whoever asked hears so. */
export function dropSend() {
  const ask = pendingSend();
  pendingSend.set(null);
  ask?.no(false);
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
  const ends = await Promise.allSettled(all.map((t) => end(t)));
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
/** `shell`: whether the tab is known to run a plain shell. */
/** `desk`: the desktop's folders, tabs, panes and sessions as views read them (decision 0184 §4). */
/** `own`: the session of each view that has one of its own, by its key (decision 0219); a view not in it follows the focus. */
export const focusExtra: { of?: (t: Tab) => { run: string | null; branch: string | null }; stopped?: () => Tab | undefined; desk?: () => unknown; own?: () => Record<string, Tab | null | { gone: true; session?: string; machine?: string }>; shell?: (t: Tab) => boolean } = {};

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
    followed.set(t ?? null);
    const told = (t: Tab) => ({ ...described(t), ...(t.kind !== "view" ? focusExtra.of?.(t) : undefined) });
    send({
      tab: t ? told(t) : null,
      ...(focusExtra.own ? { own: Object.fromEntries(Object.entries(focusExtra.own()).map(([key, on]) => [key, on && !("gone" in on) ? told(on) : on])) } : {}),
      tabs: tabs().map(described),
      // What each needs-you asks, in the CLI's words: a notification's body (decision 0173 §7); the views never see it.
      // With its id: another question is told again.
      asks: Object.fromEntries(tabs().flatMap((x) => { const a = x.ask?.(); return a ? [[x.id, { id: a.id, text: a.text }]] : []; })),
      // What a view's `machines()` answers.
      machines: machines(),
      // `look`: the desktop's light or dark; a view is loaded with it, and again when it changes.
      theme: { colour: !mono, look: lookName() },
      // The panes (decision 0184 §4).
      ...(focusExtra.desk ? { desk: focusExtra.desk() } : {}),
    });
  });
}
