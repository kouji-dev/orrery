// The panels over the tabs: Start an agent (first run and New agent), Stop and
// Quit, Commands and Keys (design/ade-terminal: first-run, new-agent, close,
// quit, commands, keys).
import { cleanup, effect, keymap, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { call, explain, params, post, request } from "./orrery.js";
import { CH, CW, base, cols, current, extCommands, label, mono, screen, say, spread, tabs, type Status, type Tab } from "./state.js";

const muted = mono ? undefined : "#8b949e";

/** A launcher from an installed extension (decision 0148), or any command. */
export interface Launcher {
  ext: string;
  id: string;
  title: string;
  command: string;
  args: string[];
  install: string | null;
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

export function addTab(t: { terminal: string; name: string; command: string; cwd: string; state?: string }) {
  const status = signal<Status>(t.state === "exited" ? "done" : t.state === "needs-you" ? "needs-you" : "working");
  const tab: Tab = { id: t.terminal, kind: "agent", name: t.name, command: t.command, cwd: t.cwd, machine: "this computer", status };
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
  const folder = signal(params.cwd);
  const look = () => {
    launchers.set(null);
    call<Launcher[]>("launchers").then(
      (l) => launchers.set(l),
      (e) => failed.set(explain(e)),
    );
  };
  look();
  const choices = () => [...(launchers() ?? []).filter((l) => l.found), null];
  const missing = () => (launchers() ?? []).filter((l) => !l.found);
  const start = () => {
    const chosen = choices()[pick()];
    const parts = chosen ? [chosen.command, ...chosen.args] : other().trim().split(/\s+/).filter(Boolean);
    if (!parts.length) return failed.set("Type the command to run, for example `claude` or `bash`.");
    const [command, ...args] = parts;
    const name = `${chosen ? chosen.id : base(command)} · ${base(folder())}`;
    const { cols, rows } = p.size();
    request<{ terminal: string }>({ t: "terminal.open", command, args, cwd: folder(), cols, rows, name }).then(
      (r) => {
        addTab({ terminal: r.terminal, name, command, cwd: folder() });
        p.opened(tabs().length - 1);
      },
      (e) => failed.set(explain(e)),
    );
  };
  useKeys({
    up: () => pick.update((i) => Math.max(0, i - 1)),
    down: () => pick.update((i) => Math.min(choices().length - 1, i + 1)),
    enter: start,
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
              ? `  ${radio(i())} ${l()!.title.padEnd(18)} found on this computer`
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
      <Text style={{ fontWeight: "700" }}> Folder</Text>
      <Input value={folder()} onChange={({ value }: any) => folder.set(value)} onSubmit={start} />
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
export function closeTab(i: number, ask: boolean) {
  const t = tabs()[i];
  if (!t) return;
  if (ask && t.kind === "agent" && t.status() === "working") return screen.set("close");
  const drop = () => tabs.update((list) => list.filter((x) => x !== t));
  if (t.kind === "view") return drop();
  request({ t: "terminal.close", terminal: t.id }).then(drop, (e) => {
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

/** Quitting closes the screen, not the agents (decision 0146 §4). */
export function quit(ask: boolean) {
  const running = tabs().filter((t) => t.kind === "agent" && t.status() !== "done");
  if (ask && running.length) return screen.set("quit");
  post("quit");
}

export function QuitPanel() {
  const running = () => tabs().filter((t) => t.kind === "agent" && t.status() !== "done");
  const stopAll = () => {
    Promise.allSettled(running().map((t) => request({ t: "terminal.close", terminal: t.id }))).then(() => post("quit"));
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
    return [...own, ...theirs];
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
