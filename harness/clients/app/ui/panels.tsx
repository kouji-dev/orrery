// The panels over the tabs: Start an agent (first run and New agent), Stop and
// Quit, Commands and Keys (design/ade-terminal: first-run, new-agent, close,
// quit, commands, keys).
import { cleanup, effect, keymap, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { ask, call, explain, params, post } from "./orrery.js";
import { CH, CW, LOCAL, alive, base, cols, current, extCommands, fromNode, hiddenViews, label, machines, mono, newFolder, screen, say, spread, tabs, views, where, type Status, type Tab } from "./state.js";

const muted = mono ? undefined : "#8b949e";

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
  found: boolean;
}

/** Binds `keys` while the component is on screen. */
function useKeys(keys: Record<string, () => void>) {
  const stop = keymap.bind(
    Object.fromEntries(Object.entries(keys).map(([k, f]) => [k, () => f()])),
    { when: "notEditing" },
  );
  cleanup(stop);
}

/** A centered box, framed, `width` cells wide. */
export function Panel(p: { title: string; hint: string; width: number; children: any }) {
  const w = () => Math.min(p.width, cols() - 2);
  return (
    <View style={{ flexGrow: 1, alignItems: "center", paddingTop: CH }}>
      <View style={{ width: w() * CW, borderWidth: 1, borderRadius: 6, paddingHorizontal: CW, paddingVertical: 12 }}>
        <View style={{ height: CH, flexDirection: "row" }}>
          <Text style={{ flexGrow: 1, fontWeight: "700" }}>{p.title}</Text>
          <Text style={{ color: muted }}>{p.hint}</Text>
        </View>
        {p.children}
      </View>
    </View>
  );
}

export function addTab(t: { terminal: string; name: string; command: string; cwd: string; state?: string; machine?: string }) {
  const status = signal<Status>(fromNode(t.state));
  const machine = t.machine ?? LOCAL;
  // Another machine's frames reach the shell as `<machine>/<terminal>` (machines.rs).
  const id = machine === LOCAL ? t.terminal : `${machine}/${t.terminal}`;
  const tab: Tab = { id, terminal: t.terminal, kind: "agent", name: t.name, command: t.command, cwd: t.cwd, machine, status, gen: signal(0) };
  tabs.update((list) => [...list, tab]);
  return tab;
}

/**
 * Start an agent: which one, in which folder. Agents found on this computer
 * come first, then those that are not installed (with where to get them),
 * then Other command (decision 0148 §3). Opening a terminal is the person's
 * act: this panel is the consent (decision 0145 §3).
 */
export function StartPanel(p: { first: boolean; size: () => { cols: number; rows: number }; opened: (i: number) => void }) {
  const launchers = signal<Launcher[] | null>(null);
  const failed = signal<string | null>(null);
  const pick = signal(0);
  const other = signal("");
  // Where (decision 0146 §5): this computer, or a machine added over SSH.
  const on = signal(where());
  where.set(LOCAL);
  const remote = () => on() !== LOCAL;
  const folder = signal(newFolder() ?? (remote() ? "" : params.cwd));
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
      (l) => launchers.set(l),
      (e) => failed.set(explain(e)),
    );
  };
  look();
  // Launchers are detected on this computer; on another machine each is offered as is.
  const choices = () => [...(launchers() ?? []).filter((l) => remote() || l.found), null];
  const missing = () => (remote() ? [] : (launchers() ?? []).filter((l) => !l.found));
  const start = () => {
    const chosen = choices()[pick()];
    const parts = chosen ? [chosen.command, ...chosen.args] : other().trim().split(/\s+/).filter(Boolean);
    if (!parts.length) return failed.set("Type the command to run, for example `claude` or `bash`.");
    if (remote() && !folder().trim()) return failed.set(`Type the folder on ${on()} the agent starts in, like /home/me/project.`);
    const [command, ...args] = parts;
    const name = `${chosen ? chosen.id : base(command)} · ${base(folder())}`;
    const { cols, rows } = p.size();
    const machine = on();
    // Orrery's own agent on this computer is drawn natively from a session, not
    // a terminal (plan 53 F2/F3); on another machine it runs in its terminal.
    if (chosen && chosen.ext === "orrery" && chosen.command === "orrery" && machine === LOCAL) {
      const tab: Tab = { id: `orrery:${Date.now()}`, terminal: "", kind: "orrery", name, command, cwd: folder(), machine, status: signal<Status>("idle"), gen: signal(0) };
      tabs.update((list) => [...list, tab]);
      return p.opened(tabs().length - 1);
    }
    const open: { t: string; [k: string]: unknown } = { t: "terminal.open", command, args, cwd: folder(), cols, rows, name };
    if (chosen?.state) open.state = chosen.state;
    ask<{ terminal: string }>(machine, open).then(
      (r) => {
        addTab({ terminal: r.terminal, name, command, cwd: folder(), machine });
        p.opened(tabs().length - 1);
      },
      (e) => failed.set(explain(e)),
    );
  };
  useKeys({
    up: () => pick.update((i) => Math.max(0, i - 1)),
    down: () => pick.update((i) => Math.min(choices().length - 1, i + 1)),
    enter: start,
    left: () => step(-1),
    right: () => step(1),
    r: look,
    escape: () => (p.first ? undefined : screen.set(null)),
  });
  const radio = (i: number) => (pick() === i ? "◉" : "○");
  return (
    <Panel title={p.first ? "Start an agent" : "New agent"} hint={p.first ? "enter" : "esc"} width={92}>
      <Text style={{ fontWeight: "700" }}> Agent</Text>
      {launchers() === null ? <Text style={{ color: muted }}>  ⠋ Looking for agent CLIs…</Text> : null}
      {launchers() !== null && choices().length === 1 ? (
        <Text style={{ color: mono ? undefined : "#f59e0b" }}>  ◆ No agent CLI found on this computer</Text>
      ) : null}
      <Each of={choices()}>
        {(l: () => Launcher | null, i: () => number) => (
          <Text onPress={() => pick.set(i())} numberOfLines={1}>
            {l()
              ? `  ${radio(i())} ${l()!.title.padEnd(18)} ${remote() ? `on ${on()}` : "found on this computer"}`
              : `  ${radio(i())} ${"Other command…".padEnd(18)} any CLI`}
          </Text>
        )}
      </Each>
      {choices()[pick()] === null ? (
        <Input value={other()} onChange={({ value }: any) => other.set(value)} onSubmit={start} placeholder="the command to run, e.g. bash" autoFocus />
      ) : null}
      <Each of={missing()}>
        {(l: () => Launcher) => (
          <Text style={{ color: muted }} numberOfLines={1}>{`    ${l().title.padEnd(18)} not installed${l().install ? ` · ${l().install}` : ""}`}</Text>
        )}
      </Each>
      {launchers() !== null && choices().length === 1 && !missing().length ? (
        <Text style={{ color: muted }}>  Install one of  claude · codex · pi  then look again.</Text>
      ) : null}
      {!p.first || machines().length > 1 ? (
        <View>
          <Text style={{ fontWeight: "700" }}> Where</Text>
          <Each of={machines()}>
            {(m: () => any) => (
              <Text
                onPress={() => (m().local || m().state === "connected" ? goTo(m().name) : undefined)}
                numberOfLines={1}
                style={{ color: m().local || m().state === "connected" ? undefined : muted }}
              >
                {m().local
                  ? `  ${on() === m().name ? "◉" : "○"} ${LOCAL}`
                  : `  ${on() === m().name ? "◉" : "○"} ${m().name.padEnd(16)} ssh   ${m().state === "connected" ? "● connected" : "○ offline"}`}
              </Text>
            )}
          </Each>
          <Text onPress={() => screen.set("machine-add")} style={{ color: muted }}>    + Add a machine…</Text>
        </View>
      ) : null}
      <Text style={{ fontWeight: "700" }}> Folder</Text>
      <Input value={folder()} onChange={({ value }: any) => folder.set(value)} onSubmit={start} placeholder={remote() ? `the folder on ${on()}, e.g. /home/me/project` : ""} />
      {failed() ? <Text numberOfLines={3} style={{ color: mono ? undefined : "#f85149" }}>{` ✗ ${failed()}`}</Text> : null}
      <View style={{ height: CH, flexDirection: "row", justifyContent: "flex-end" }}>
        <Text onPress={look}>{label("Look again")}   </Text>
        {p.first ? null : <Text onPress={() => screen.set(null)}>{label("Cancel")}   </Text>}
        <Text onPress={start} style={{ fontWeight: "700" }}>{label("Start")} </Text>
      </View>
      {p.first ? (
        <Text style={{ color: muted }} onPress={() => screen.set("extensions")}>
          {spread(" Want changes, files or a diff beside your agent?", label("Browse extensions"), 86)}
        </Text>
      ) : null}
    </Panel>
  );
}

/** Closing a tab stops its agent: a working one asks first (decision 0146 §4). */
export function closeTab(i: number, confirm: boolean) {
  const t = tabs()[i];
  if (!t) return;
  // `confirm`, not `ask`: `ask` is the node call used below.
  if (confirm && t.kind === "agent" && (t.status() === "working" || t.status() === "needs-you")) return screen.set("close");
  const drop = () => tabs.update((list) => list.filter((x) => x !== t));
  if (t.kind === "view" || t.kind === "orrery") return drop();
  ask(t.machine, { t: "terminal.close", terminal: t.terminal }).then(drop, (e) => {
    say(`✗ ${explain(e)}`);
    drop();
  });
}

export function StopPanel(p: { index: () => number }) {
  const t = () => tabs()[p.index()];
  const stop = () => {
    screen.set(null);
    closeTab(p.index(), false);
  };
  useKeys({ enter: stop, escape: () => screen.set(null) });
  return (
    <Panel title={`Stop ${t()?.name ?? "this agent"}?`} hint="esc" width={60}>
      <Text> It is still working. Stopping ends its session.</Text>
      <View style={{ height: CH, flexDirection: "row", justifyContent: "flex-end" }}>
        <Text onPress={() => screen.set(null)}>{label("Cancel")}   </Text>
        <Text onPress={stop} style={{ color: mono ? undefined : "#f85149", fontWeight: "700" }}>
          {label("Stop and close")}
        </Text>
      </View>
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

export function SendPanel() {
  const s = () => pendingSend();
  const done = (yes: boolean, always = false) => {
    const ask = s();
    pendingSend.set(null);
    screen.set(null);
    if (!ask) return;
    if (yes && always) sendAllowed.add(ask.ext);
    if (yes) ask.go();
    else ask.no();
  };
  useKeys({ enter: () => done(true), escape: () => done(false), a: () => done(true, true) });
  const lines = () => (s()?.text ?? "").split(/\r?\n/);
  const shown = () =>
    lines().slice(0, 6).map((l) => ` ${l.slice(0, 70)}`).join("\n") +
    (lines().length > 6 ? `\n … ${lines().length - 6} more lines` : "");
  return (
    <Panel title={`Send to ${s()?.agent ?? "the agent"}?`} hint="esc" width={78}>
      <Text>{` ${s()?.ext ?? "An extension"} wants to type this into ${s()?.agent ?? "the agent"}, then press Enter:`}</Text>
      <Text>{shown()}</Text>
      <View style={{ height: CH, flexDirection: "row", justifyContent: "flex-end" }}>
        <Text onPress={() => done(false)}>{label("Cancel")}   </Text>
        <Text onPress={() => done(true, true)}>{label(`Always for ${s()?.ext ?? "it"}`)}   </Text>
        <Text onPress={() => done(true)} style={{ fontWeight: "700" }}>{label("Send")}</Text>
      </View>
    </Panel>
  );
}

/** Quitting closes the screen, not the agents (decision 0146 §4). */
export function quit(ask: boolean) {
  const running = tabs().filter((t) => t.kind === "agent" && alive(t.status()));
  if (ask && running.length) return screen.set("quit");
  post("quit");
}

export function QuitPanel() {
  const running = () => tabs().filter((t) => t.kind === "agent" && alive(t.status()));
  const stopAll = () => {
    Promise.allSettled(running().map((t) => ask(t.machine, { t: "terminal.close", terminal: t.terminal }))).then(() => post("quit"));
  };
  useKeys({ enter: () => post("quit"), escape: () => screen.set(null) });
  return (
    <Panel title="Quit Orrery?" hint="esc" width={78}>
      <Text>{` ${running().length} agent${running().length === 1 ? "" : "s"} keep running. They will be here when you open Orrery again.`}</Text>
      <View style={{ height: CH, flexDirection: "row", justifyContent: "flex-end" }}>
        <Text onPress={() => screen.set(null)}>{label("Cancel")}   </Text>
        <Text onPress={stopAll}>{label("Stop every agent and quit")}   </Text>
        <Text onPress={() => post("quit")} style={{ fontWeight: "700" }}>{label("Quit")}</Text>
      </View>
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
  [":", "Commands", "commands"],
  ["?", "Keys", "keys"],
  ["q", "Quit", "quit"],
  ["ctrl+space twice", "Send ctrl+space to the agent", ""],
];

export function ListPanel(p: { kind: "commands" | "keys"; run: (what: string) => void }) {
  const pick = signal(0);
  const entries = () => {
    const own = KEYS.filter(([, , what]) => p.kind === "keys" || what).map(([key, title, what]) => ({ key, title, what }));
    if (p.kind === "keys") return own;
    const theirs = extCommands().map((c) => ({ key: c.ext, title: c.name, what: `ext:${c.key}:${c.name}` }));
    // A view Layout mode hid (`[layout] hidden`) comes back from here.
    const hidden = hiddenViews().map((k) => ({ key: "", title: `Show ${views().find((v) => v.key === k)?.title ?? k}`, what: `show:${k}` }));
    return [...own, ...hidden, ...theirs];
  };
  useKeys({
    up: () => pick.update((i) => Math.max(0, i - 1)),
    down: () => pick.update((i) => Math.min(entries().length - 1, i + 1)),
    enter: () => p.run(entries()[pick()]?.what ?? ""),
    escape: () => screen.set(null),
  });
  return (
    <Panel title={p.kind === "keys" ? "Keys" : "Commands"} hint="esc" width={64}>
      {p.kind === "keys" ? <Text style={{ color: muted }}> {params.leader}, then one key. Every other key belongs to the agent.</Text> : null}
      <Each of={entries()}>
        {(e: () => { key: string; title: string; what: string }, i: () => number) => (
          <Text onPress={() => p.run(e().what)} style={{ fontWeight: pick() === i() ? "700" : "400" }} numberOfLines={1}>
            {`${pick() === i() ? "▌" : " "} ${e().title.padEnd(34)} ${e().key}`}
          </Text>
        )}
      </Each>
    </Panel>
  );
}

/** Keeps the focused tab's terminal size for New agent's `terminal.open`. */
/** A tab as views see it (`@getorrery/app`'s `focused()` and `tabs()`). */
function described(t: Tab) {
  return { terminal: t.id, name: t.name, command: t.command, cwd: t.cwd, machine: t.machine, state: t.status(), kind: t.kind, view: t.viewKey };
}

export function trackFocus() {
  effect(() => {
    const t = current();
    post("focus", {
      tab: t ? described(t) : null,
      tabs: tabs().map(described),
      theme: { colour: !mono },
    });
  });
}
