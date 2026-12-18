// The panels over the tabs: Start an agent (first run and New agent), Stop and
// Quit, Commands and Keys (design/ade-terminal: first-run, new-agent, close,
// quit, commands, keys).
import { cleanup, effect, keymap, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { Badge, Button, Kbd, lookName, clamp } from "./sdk/ui.js";
import { ask, call, explain, params, post } from "./orrery.js";
import { PLAIN } from "./state.js";
import { onChange } from "./changed.js";
import { C, CH, CW, LOCAL, active, alive, askFrom, badge, base, cols, current, extCommands, fromNode, hiddenViews, machineLabel, machines, mono, newFolder, newSaved, screen, say, tabs, views, where, type Status, type Tab } from "./state.js";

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

/** Binds `keys` while the component is on screen. */
export function useKeys(keys: Record<string, () => void>) {
  const stop = keymap.bind(
    Object.fromEntries(Object.entries(keys).map(([k, f]) => [k, () => f()])),
    { when: "notEditing" },
  );
  cleanup(stop);
}

/** Buttons flush right (put a `<Gap />` between two). */
export function Buttons(p: { children: any }) {
  return <View style={{ height: CH, flexDirection: "row", justifyContent: "flex-end" }}>{p.children}</View>;
}
/** One cell on whatever is behind it. */
export const Gap = () => <Text> </Text>;

/**
 * A centered panel (`.chip` header, `.bgp` body), `width` cells wide; without
 * colour it is framed instead. `below` sits under it, outside the panel.
 */
export function Panel(p: { title: string; hint: string; width: number; children: any; below?: any }) {
  const w = () => Math.min(p.width, cols() - 2);
  return (
    <View style={{ flexGrow: 1, alignItems: "center", paddingTop: CH }}>
      <View style={{ width: w() * CW, backgroundColor: C.bar, ...(mono ? { borderWidth: 1, borderRadius: 6 } : {}) }}>
        <View style={{ height: CH, flexDirection: "row", backgroundColor: C.chip }}>
          <Text style={{ flexGrow: 1, fontWeight: "700" }}>{` ${p.title}`}</Text>
          <Text style={{ color: C.d }}>{`${p.hint} `}</Text>
        </View>
        <View style={{ paddingHorizontal: CW, paddingVertical: CH }}>{p.children}</View>
      </View>
      {p.below ?? null}
    </View>
  );
}

/**
 * A choice in a panel: `◉` and the selection's tint when chosen, `○` and dim when not. One paragraph of
 * spans, as every row with a lone glyph is: a glyph in a Text of its own is laid out as a status dot, a Cell apart.
 */
function Choice(p: { on: boolean; title: string; tail?: string; badge?: { text: string; fg?: string; bg?: string }; off?: boolean; onPress: () => void }) {
  return (
    <Text onPress={p.onPress} style={{ ...clamp(1), backgroundColor: p.on ? C.selP : undefined }}>
      <Text style={{ color: p.on ? C.ac : p.off ? C.dd : C.d }}>{`  ${p.on ? "◉" : "○"} `}</Text>
      <Text style={{ fontWeight: p.on ? "700" : "400", color: p.off ? C.dd : undefined }}>{`${p.title.padEnd(18)} `}</Text>
      {p.tail ? <Text style={{ color: p.off ? C.dd : p.on ? C.d2 : C.d }}>{p.tail}</Text> : null}
      {p.badge ? <Text style={{ color: p.badge.fg, backgroundColor: p.badge.bg }}>{` ${p.badge.text} `}</Text> : null}
    </Text>
  );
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

/**
 * Start an agent: which one, in which folder. Agents found on this computer
 * come first, then those that are not installed (with where to get them),
 * then Other command (decision 0148 §3). Opening a terminal is the person's
 * act: this panel is the consent (decision 0145 §3).
 */
export function StartPanel(p: { first: boolean; size: () => { cols: number; rows: number }; opened: (i: number) => void }) {
  const { launchers, failed, pick, other, on, saved, remote, folder, goTo, step, look, choices, missing, own, resumes, problem, start, ready, model, effort, models, efforts } = startModel(p);
  // default, then each id, then default again.
  const cycle = (s: typeof model, list: string[]) => list.length && s.set(list[list.indexOf(s()) + 1] ?? "");
  useKeys({
    up: () => pick.update((i) => Math.max(0, i - 1)),
    down: () => pick.update((i) => Math.min(choices().length - 1, i + 1)),
    enter: start,
    left: () => step(-1),
    right: () => step(1),
    r: look,
    m: () => cycle(model, models()),
    e: () => cycle(effort, efforts()),
    escape: () => (p.first ? undefined : screen.set(null)),
  });
  // Rows shown only for a launcher that lists them: one that lists nothing draws as before.
  const knob = (title: string, s: typeof model, list: () => string[], key: string) =>
    list().length ? (
      <Text style={{ ...clamp(1) }} onPress={() => cycle(s, list())}>
        <Text style={{ color: C.d }}>{` ${title.padEnd(8)}`}</Text>
        <Text style={{ fontWeight: "700" }}>{s() || "default"}</Text>
        <Text style={{ color: C.d }}>{`   ${key} to change`}</Text>
      </Text>
    ) : null;
  return (
    <Panel
      title={p.first ? "Start an agent" : "New agent"}
      hint={p.first ? "enter" : "esc"}
      width={92}
      below={
        p.first ? (
          <View style={{ height: CH, flexDirection: "row", paddingTop: CH }}>
            <Text style={{ color: C.d }}>Want changes, files or a diff beside your agent?   </Text>
            <Button text="Browse extensions" onPress={() => screen.set("extensions")} />
          </View>
        ) : null
      }
    >
      {saved ? (
        <Text style={{ ...clamp(1) }}>
          <Text style={{ color: C.d }}> Saved agent  </Text>
          <Text style={{ fontWeight: "700" }}>{saved.name}</Text>
          <Text style={{ color: C.d }}>{[saved.project, saved.branch].filter(Boolean).map((x) => `  ·  ${x}`).join("")}</Text>
        </Text>
      ) : null}
      {saved ? <Text> </Text> : null}
      <Text style={{ color: C.d }}> Agent</Text>
      {launchers() === null ? (
        <View style={{ height: CH, flexDirection: "row" }}>
          <Text style={{ color: C.ac }}>  ⠋ </Text>
          <Text style={{ color: C.d }}>Looking for agent CLIs…</Text>
        </View>
      ) : null}
      {launchers() !== null && choices().length === 1 ? (
        <View style={{ height: CH, flexDirection: "row" }}>
          <Text> </Text>
          <Badge text="◆ No agent CLI found on this computer" fg={C.at} bg={C.bgAtP} />
        </View>
      ) : null}
      <Each of={choices().slice(0, -1)}>
        {(l: () => Launcher | null, i: () => number) => (
          <Choice on={pick() === i()} title={l()!.title} tail={remote() ? `on ${on()}` : "found on this computer"} onPress={() => pick.set(i())} />
        )}
      </Each>
      <Each of={missing()}>
        {(l: () => Launcher) => (
          <Text style={{ ...clamp(1), color: C.d }}>{`    ${l().title.padEnd(18)} not installed${l().install ? ` · ${l().install}` : ""}`}</Text>
        )}
      </Each>
      <Choice on={pick() === choices().length - 1} title="Other command…" tail="any CLI" onPress={() => pick.set(choices().length - 1)} />
      {choices()[pick()] === null ? (
        <Input value={other()} onChange={({ value }: any) => other.set(value)} onSubmit={start} placeholder="the command to run, e.g. bash" autoFocus />
      ) : null}
      {knob("Model", model, models, "m")}
      {knob("Effort", effort, efforts, "e")}
      {launchers() !== null && choices().length === 1 && !missing().length ? (
        <Text style={{ color: C.d }}>  Install one of  claude · codex · pi  then look again.</Text>
      ) : null}
      {!p.first || machines().length > 1 ? (
        <View>
          <Text style={{ color: C.d }}> Where</Text>
          {/* Not an SSH entry the relay shadows (decision 0161 §3): that machine is listed once. */}
          <Each of={machines().filter((m) => !m.unused)}>
            {(m: () => any) => (
              <Choice
                on={on() === m().name}
                off={!ready(m())}
                title={machineLabel(m().name)}
                tail={m().local ? undefined : `${m().how ?? "ssh"}  `}
                badge={m().local ? undefined : badge(m(), true)}
                onPress={() => (ready(m()) ? goTo(m().name) : undefined)}
              />
            )}
          </Each>
          <Text onPress={() => screen.set("machine-add")} style={{ color: C.ac }}>    + Add a machine…</Text>
        </View>
      ) : null}
      <Text style={{ color: C.d }}> Folder</Text>
      <Input value={folder()} onChange={({ value }: any) => folder.set(value)} onSubmit={start} placeholder={remote() ? `the folder on ${on()}, e.g. /home/me/project` : ""} />
      {saved && launchers() !== null ? (
        problem() ? (
          <Text style={{ ...clamp(2), color: C.er }}>{` ✗ ${problem()}`}</Text>
        ) : own() ? (
          <Text style={{ color: resumes() ? C.ok : C.d }}>
            {resumes() ? " ↻ resumes its session" : own()!.resume?.length ? " ↻ opens fresh: it has no saved session" : ` ↻ opens fresh: ${own()!.title} cannot resume`}
          </Text>
        ) : null
      ) : null}
      {failed() && failed() !== problem() ? <Text style={{ ...clamp(3), color: C.er }}>{` ✗ ${failed()}`}</Text> : null}
      <Buttons>
        <Button text="Look again" onPress={look} />
        <Gap />
        {p.first ? null : <Button text="Cancel" onPress={() => screen.set(null)} />}
        {p.first ? null : <Gap />}
        <Button text="Start" kind="primary" onPress={start} />
        <Gap />
      </Buttons>
    </Panel>
  );
}

/** Closing a tab stops its agent: one that is working, or whose state is not known, asks first (decision 0146 §4). */
export function closeTab(i: number, confirm: boolean) {
  const t = tabs()[i];
  if (!t) return;
  // `confirm`, not `ask`: `ask` is the node call used below. `running` is a CLI that reports no state: it may be
  // working. A finished (`done`) or idle one closes at once, as the board says.
  if (confirm && t.kind === "agent" && ["running", "working", "needs-you"].includes(t.status())) return screen.set("close");
  const drop = () => {
    const at = tabs().indexOf(t);
    tabs.update((list) => list.filter((x) => x !== t));
    // The tab shown stays shown: a tab before it moves it left by one; closing the last one shows the one before.
    if (at >= 0 && (at < active() || active() >= tabs().length)) active.set(Math.max(0, active() - 1));
  };
  if (t.kind === "view" || t.kind === "orrery") return drop();
  ask(t.machine, { t: "terminal.close", terminal: t.terminal }).then(drop, (e) => {
    say(`✗ ${explain(e)}`);
    drop();
  });
}

/** Stop's answer: close the tab at `index` without asking again. */
export function stopTab(index: number) {
  screen.set(null);
  closeTab(index, false);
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

/** Rename the agent (the terminal ADE): one line, enter saves, esc leaves the name as it was. */
export function RenamePanel() {
  const t = renaming();
  const value = signal(t?.name ?? "");
  const failed = signal<string | null>(null);
  const close = () => {
    renaming.set(null);
    screen.set(null);
  };
  const save = () => {
    if (!t) return close();
    const why = nameProblem(value());
    if (why) return failed.set(why);
    renameAgent(t, value()).then((no) => (no ? failed.set(no) : close()));
  };
  useKeys({ escape: close });
  return (
    <Panel title={`Rename ${t?.name ?? "the agent"}`} hint="esc" width={60}>
      <Input value={value()} onChange={({ value: v }: any) => value.set(v)} onSubmit={save} autoFocus />
      {failed() ? <Text style={{ ...clamp(2), color: C.er }}>{` ✗ ${failed()}`}</Text> : null}
      <Buttons>
        <Button text="Cancel" onPress={close} />
        <Gap />
        <Button text="Rename" kind="primary" onPress={save} />
        <Gap />
      </Buttons>
    </Panel>
  );
}

export function StopPanel(p: { index: () => number }) {
  const t = () => tabs()[p.index()];
  const stop = () => stopTab(p.index());
  useKeys({ enter: stop, escape: () => screen.set(null) });
  return (
    <Panel title={`Stop ${t()?.name ?? "this agent"}?`} hint="esc" width={60}>
      <Text>{` It is still ${t()?.status() === "running" ? "running" : "working"}. Stopping ends its session.`}</Text>
      <Buttons>
        <Button text="Cancel" onPress={() => screen.set(null)} />
        <Gap />
        <Button text="Stop and close" kind="danger" onPress={stop} />
        <Gap />
      </Buttons>
    </Panel>
  );
}

/**
 * A view's `agent.send` (decision 0153): nothing types into an agent until the
 * person says yes, in a panel the app draws. "Always" holds for that extension
 * until the ADE closes; it is never written anywhere.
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

export function SendPanel() {
  const s = () => pendingSend();
  const done = answerSend;
  useKeys({ enter: () => done(true), escape: () => done(false), a: () => done(true, true) });
  const lines = () => (s()?.text ?? "").split(/\r?\n/);
  const shown = () =>
    lines().slice(0, 6).map((l) => ` ${l.slice(0, 70)}`).join("\n") +
    (lines().length > 6 ? `\n … ${lines().length - 6} more lines` : "");
  return (
    <Panel title={`Send to ${s()?.agent ?? "the agent"}?`} hint="esc" width={78}>
      <Text>{` ${s()?.ext ?? "An extension"} wants to type this into ${s()?.agent ?? "the agent"}, then press Enter:`}</Text>
      <Text>{shown()}</Text>
      <Buttons>
        <Button text="Cancel" onPress={() => done(false)} />
        <Gap />
        <Button text={`Always for ${s()?.ext ?? "it"}`} onPress={() => done(true, true)} />
        <Gap />
        <Button text="Send" kind="primary" onPress={() => done(true)} />
        <Gap />
      </Buttons>
    </Panel>
  );
}

/** Quitting closes the screen, not the agents (decision 0146 §4). */
export function quit(ask: boolean) {
  const running = tabs().filter((t) => t.kind === "agent" && alive(t.status()));
  if (ask && running.length) return screen.set("quit");
  post("quit");
}

/** The agents that keep running when the screen quits. */
export const runningAgents = () => tabs().filter((t) => t.kind === "agent" && alive(t.status()));
/** Stops every running agent, then quits. */
export function stopAllAndQuit() {
  Promise.allSettled(runningAgents().map((t) => ask(t.machine, { t: "terminal.close", terminal: t.terminal }))).then(() => post("quit"));
}

export function QuitPanel() {
  const running = runningAgents;
  const stopAll = stopAllAndQuit;
  // Every button has a key (decision 0146 §3): `s` stops them all.
  useKeys({ enter: () => post("quit"), s: stopAll, escape: () => screen.set(null) });
  return (
    <Panel title="Quit Orrery?" hint="esc" width={78}>
      <Text>{` ${running().length} agent${running().length === 1 ? "" : "s"} keep running. They will be here when you open Orrery again.`}</Text>
      <Buttons>
        <Button text="Cancel" onPress={() => screen.set(null)} />
        <Gap />
        <Button text="Stop every agent and quit" kind="danger" onPress={stopAll} />
        <Gap />
        <Button text="Quit" kind="primary" onPress={() => post("quit")} />
        <Gap />
      </Buttons>
    </Panel>
  );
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
  // The desktop's own screens, in its palette only.
  if (params.desktop)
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
  // What extensions add to the tab's menu: a terminal has no context menu (decision 0190 §7), so they are here.
  const t = current();
  const added = t && !params.desktop ? tabItems(t).map((i, n) => ({ key: i.ext, title: i.stopped ? `${i.title} (stopped)` : i.title, what: `menu:${n}`, leader: false })) : [];
  return [...own, ...hidden, ...theirs, ...added];
}

/** An item an extension adds to a named menu (`[[menu]]`), as the host lists it (`orrery.menuItems`). */
type MenuItem = { menu: string; ext: string; extTitle?: string; title: string; action: string; input: string[]; when?: string | null; stopped?: boolean };
/** The items added to the app's menus, read when Commands opens. */
export const menuItems = signal<MenuItem[]>([]);
/** The shown tab as `app.tab`'s subject (the desktop's `MENUS` in desktop/ui/menus.ts): its id, name and kind. */
const tabSubject = (t: Tab): Record<string, unknown> => ({ tab: t.id, name: t.name, kind: t.kind === "view" ? "view" : "session" });
/** `app.tab`'s items whose fixed `when` holds for `t` (a text field equal to it, or a path ending in `.<when>`). */
function tabItems(t: Tab): MenuItem[] {
  const s = Object.values(tabSubject(t));
  const holds = (w?: string | null) => !w || s.some((v) => typeof v === "string" && (v === w || v.toLowerCase().endsWith(`.${w.toLowerCase()}`)));
  return menuItems().filter((i) => i.menu === "app.tab" && holds(i.when));
}
/** Runs the added item `n` (of `tabItems`) on the shown tab, for a palette caller; a failure, or a stopped extension, is said. */
function runMenuItem(n: number) {
  const t = current();
  const i = t && tabItems(t)[n];
  if (!t || !i) return;
  const action = i.action;
  screen.set(null);
  if (i.stopped) return say(`✗ ${i.extTitle ?? i.ext} is stopped: start it in Extensions (leader e), then try again`);
  const subject = tabSubject(t);
  const input = Object.fromEntries(i.input.filter((k) => subject[k] !== undefined).map((k) => [k, subject[k]]));
  call("runAction", { id: action, input, caller: { kind: "palette" } }).then(
    () => undefined,
    (e) => say(`✗ ${explain(e)}`),
  );
}

export function ListPanel(p: { kind: "commands" | "keys"; run: (what: string) => void }) {
  const pick = signal(0);
  const entries = () => listEntries(p.kind);
  if (p.kind === "commands") call<{ items: MenuItem[] }>("menuItems").then((r) => menuItems.set(r?.items ?? []), () => undefined);
  const go = (what: string) => (what.startsWith("menu:") ? runMenuItem(Number(what.slice(5))) : p.run(what));
  useKeys({
    up: () => pick.update((i) => Math.max(0, i - 1)),
    down: () => pick.update((i) => Math.min(entries().length - 1, i + 1)),
    enter: () => go(entries()[pick()]?.what ?? ""),
    escape: () => screen.set(null),
  });
  return (
    <Panel title={p.kind === "keys" ? "Keys" : "Commands"} hint="esc" width={64}>
      {p.kind === "keys" ? (
        <View style={{ height: CH * 2, flexDirection: "row" }}>
          <Text> </Text>
          <Kbd k={params.leader} />
          <Text style={{ color: C.d }}>  then one key. Every other key belongs to the agent.</Text>
        </View>
      ) : null}
      <Each of={entries()}>
        {(e: () => { key: string; title: string; what: string; leader: boolean }, i: () => number) => {
          const on = () => pick() === i();
          const bg = () => (on() ? C.selP : undefined);
          // Keys: the key chip, then what it does. Commands: what it does, then ctrl+space and its key.
          return p.kind === "keys" ? (
            <View style={{ height: CH, flexDirection: "row", backgroundColor: bg() }}>
              <Text onPress={() => p.run(e().what)}>{on() && mono ? "▌" : " "}</Text>
              <Kbd k={e().key} />
              <Text onPress={() => p.run(e().what)} style={{ ...clamp(1), fontWeight: on() ? "700" : "400" }}>
                {`${" ".repeat(Math.max(2, 12 - e().key.length))}${e().title}`}
              </Text>
            </View>
          ) : (
            <View style={{ height: CH, flexDirection: "row", backgroundColor: bg() }}>
              <Text onPress={() => go(e().what)} style={{ ...clamp(1), flexGrow: 1, fontWeight: on() ? "700" : "400" }}>
                {`${on() && mono ? "▌" : " "} ${e().title}`}
              </Text>
              {e().leader ? <Kbd k={params.leader} /> : null}
              {e().leader ? <Text> </Text> : null}
              {e().key ? (e().leader ? <Kbd k={e().key} /> : <Text style={{ color: C.d }}>{e().key}</Text>) : null}
              <Text> </Text>
            </View>
          );
        }}
      </Each>
    </Panel>
  );
}

/** Keeps the focused tab's terminal size for New agent's `terminal.open`. */
/** A tab as views see it (`@getorrery/app`'s `focused()` and `tabs()`). */
function described(t: Tab) {
  return { terminal: t.id, name: t.name, command: t.command, cwd: t.cwd, machine: t.machine, state: t.status(), kind: t.kind, view: t.viewKey };
}

/**
 * The desktop's sessions (decision 0164 §6): what runs in the focused one (a launcher's id, or null for a shell)
 * and its branch, added to the tab a view is told of. The desktop sets it; the terminal never does.
 */
/** `stopped`: the focused pane's session when it has no terminal (a stand-in with its name and folder), so its views read its folder without starting it. */
/** `desk`: the desktop's folders, tabs, panes and sessions as views read them (decision 0184 §4). */
export const focusExtra: { of?: (t: Tab) => { run: string | null; branch: string | null }; stopped?: () => Tab | undefined; desk?: () => unknown } = {};

export function trackFocus() {
  // The desktop: a view's tab (a file being edited) keeps the views on the agent it was opened from, so the
  // Files tree and Changes do not empty when a file takes the centre. A terminal's tab bar keeps its own rule.
  let agent: Tab | undefined;
  // A tab's status flips often; the views hear the focus only when what they read changed.
  const send = onChange((focus: unknown) => post("focus", focus));
  effect(() => {
    const shown = current();
    if (shown?.kind !== "view") agent = shown;
    else if (agent && !tabs().includes(agent)) {
      // Its session closed: refuse rather than show another session's data (UX A23).
      agent = undefined;
      if (params.desktop) say("✗ The session this view was opened on is closed: open the view again from a session's tab");
    }
    const t = (params.desktop ? focusExtra.stopped?.() : undefined) ?? (params.desktop && shown?.kind === "view" ? (agent ?? shown) : shown);
    const extra = params.desktop && t && t.kind !== "view" ? focusExtra.of?.(t) : undefined;
    send({
      tab: t ? { ...described(t), ...extra } : null,
      tabs: tabs().map(described),
      // What each needs-you asks, in the CLI's words: a notification's body (decision 0173 §7); the views never see it.
      asks: Object.fromEntries(tabs().flatMap((x) => (x.ask?.()?.text ? [[x.id, x.ask!()!.text]] : []))),
      // What a view's `machines()` answers.
      machines: machines(),
      // `look`: the desktop's light or dark; a view is loaded with it, and again when it changes.
      theme: { colour: !mono, look: lookName() },
      // The desktop's panes (decision 0184 §4); the terminal has none.
      ...(params.desktop && focusExtra.desk ? { desk: focusExtra.desk() } : {}),
    });
  });
}
