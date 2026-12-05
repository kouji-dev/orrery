// The bottom dock's Terminal tab: plain terminals running the person's shell beside the agents (the old ADE's
// terminal panel). Each is a node terminal like an agent's, named `PLAIN…` on the node so it is never an agent.
import * as nsh from "nsh";
import { cleanup, computed, effect, signal, untracked, Text, View } from "nsh";
import { Button, Icon, IconButton, Modal, Muted, Scroll, ds, keymap, palette } from "@getorrery/app/ui";
import { ask, explain, on, params } from "app/orrery.js";
import { LOCAL, PLAIN, current, desktopCommands, plainTab, say, screen, shells, tabs, type Tab } from "app/state.js";
import { KEYS, renameAgent, renaming as agentRenaming } from "app/panels.js";
import { AgentTerminal } from "app/terminal.js";
import { NameField, Splitter } from "./bits.js";
import { GRIP, SHELL_ROW, belowOpen, dockTerminals, narrow, overlay, shellArea, shellFocus, shellHalf, shellShown, shellSize, shellSplit, terminalsShown, type Rect } from "./shell.js";

const windows = () => String((nsh as any).platform?.os ?? "") === "windows" || /^[A-Za-z]:[\\/]/.test(params.cwd);
/** The shells tried in order: the first one the node finds on PATH runs. Elsewhere `sh` starts `$SHELL`, else bash. */
const SHELLS = (): [string, string[]][] => (windows() ? [["pwsh", ["-NoLogo"]], ["powershell", ["-NoLogo"]], ["cmd", []]] : [["sh", ["-c", 'exec "${SHELL:-bash}"']]]);

/** Why the dock has no terminal to show (no node, no shell found, a refusal), with what to do. */
export const dockError = signal<string | null>(null);
const opening = signal(false);
/** The plain terminal whose close waits for a yes; the one being renamed. */
const closing = signal<Tab | null>(null);
const renaming = signal<string | null>(null);

/** The terminals the row lists: a split's right one sits in its left one's entry (not when narrow: no split). */
const tops = computed(() => (narrow() ? shells() : shells().filter((s) => !s.beside || !shells().some((x) => x.id === s.beside))));
const partner = (t: Tab | undefined) => (t && !narrow() ? shells().find((s) => s.beside === t.id) : undefined);
/** The entry the dock shows: the one picked (or the left of its split), else the first. */
const shownTop = computed(() => {
  const s = shells().find((x) => x.id === shellShown());
  const top = s?.beside && !narrow() ? shells().find((x) => x.id === s.beside) : s;
  return top ?? tops()[0];
});
const split = () => !!partner(shownTop());

/** The focused agent's folder on this computer, else the workspace. */
function folder(): string {
  const t = current();
  return t && t.kind !== "view" && t.machine === LOCAL && t.cwd ? t.cwd : params.cwd;
}
const nextLabel = (word: string) => {
  let n = 1;
  while (shells().some((s) => s.name === `${word} ${n}`)) n++;
  return `${word} ${n}`;
};

/** Opens a plain terminal: beside another (a split), or in place of an exited one (`replace`). */
function start(o: { beside?: string; replace?: Tab } = {}): Promise<Tab | null> {
  if (params.nodeError) {
    dockError.set(`No node to run a terminal: ${params.nodeError}. Start it with \`orrery node up\`, then reopen the window.`);
    return Promise.resolve(null);
  }
  if (opening()) return Promise.resolve(null);
  opening.set(true);
  dockError.set(null);
  const cwd = o.replace?.cwd ?? folder();
  const size = shellSize(o.beside ? shellHalf("right") : shellArea());
  const tried: string[] = [];
  const attempt = (list: [string, string[]][]): Promise<Tab | null> => {
    const [[command, args], ...rest] = list;
    tried.push(command);
    const label = o.replace?.name ?? nextLabel(command === "sh" ? "shell" : command);
    return ask<{ terminal: string }>(LOCAL, { t: "terminal.open", command, args, cwd, cols: size.cols, rows: size.rows, name: PLAIN + label }).then(
      (r) => {
        const tab: Tab = { ...plainTab({ terminal: r.terminal, name: label, command, cwd }), beside: o.beside ?? o.replace?.beside };
        const old = o.replace?.id;
        shells.update((l) => (old ? l.map((x) => (x.id === old ? tab : x.beside === old ? { ...x, beside: tab.id } : x)) : [...l, tab]));
        if (!o.beside) shellShown.set(tab.id);
        shellFocus.set(tab.id);
        return tab;
      },
      (e): Promise<Tab | null> | null => {
        const why = explain(e);
        if (/PATH/.test(why) && rest.length) return attempt(rest);
        dockError.set(
          /PATH/.test(why)
            ? `No shell found: tried ${windows() ? tried.join(", ") : "$SHELL, then bash"}. Install PowerShell or put one of them on PATH, then press + to try again.`
            : `The terminal did not start: ${why}`,
        );
        return null;
      },
    );
  };
  return attempt(SHELLS()).finally(() => opening.set(false));
}

/** Shows the dock's Terminal tab; with no terminal yet, opens one. */
function show() {
  belowOpen.set(true);
  dockTerminals.set(true);
  if (!shells().length) return void start();
  const t = shownTop();
  if (t) shellFocus.set(t.id);
}
function toggle() {
  if (terminalsShown()) {
    belowOpen.set(false);
    shellFocus.set(null);
  } else show();
}
function newOne() {
  belowOpen.set(true);
  dockTerminals.set(true);
  void start();
}
/** A terminal splits right once, as the old ADE's did; under 900 points there is no room for two. */
function splitRight() {
  if (narrow()) return say("✗ The window is too narrow to split a terminal: make it wider than 900 points, then split again.");
  show();
  const left = shownTop();
  if (!left) return;
  if (partner(left)) return say(`${left.name} is split already: close one half to split again.`);
  void start({ beside: left.id });
}

/** Closes a plain terminal; one whose shell still runs asks first (`confirm`). Its split's other half stays. */
function close(t: Tab, confirm: boolean) {
  if (confirm && t.status() !== "exited") return closing.set(t);
  closing.set(null);
  const other = partner(t) ?? shells().find((x) => x.id === t.beside);
  shells.update((l) => l.filter((x) => x.id !== t.id).map((x) => (x.beside === t.id ? { ...x, beside: undefined } : x)));
  if (shellShown() === t.id) shellShown.set(other?.id ?? tops()[0]?.id ?? null);
  if (shellFocus() === t.id) shellFocus.set(other?.id ?? null);
  ask(LOCAL, { t: "terminal.close", terminal: t.terminal }).catch((e) => say(`✗ ${t.name} did not close: ${explain(e)}`));
}

/** An exited shell starts again in its place, in its folder, under its name. */
function restart(t: Tab) {
  ask(LOCAL, { t: "terminal.close", terminal: t.terminal }).catch(() => {});
  void start({ replace: t });
}

/** Starts the dock's logic once: its commands, its leader keys, the keys going back to an agent shown anew. */
export function watchShells() {
  desktopCommands.run = (what) => (what === "terminal" ? toggle() : what === "terminal-new" ? newOne() : splitRight());
  // The palette and the keys' list read KEYS; the desktop adds its own before the last line (the leader twice).
  if (!KEYS.some(([, , what]) => what === "terminal"))
    KEYS.splice(KEYS.length - 1, 0, ["T", "Terminal: show or hide", "terminal"], ["+", "New terminal", "terminal-new"], ["S", "Split the terminal right", "terminal-split"]);
  on("leader", (l) => {
    const k = l?.key;
    if (k === "T") toggle();
    else if (k === "+") newOne();
    else if (k === "S") splitRight();
  });
  effect(() => {
    current();
    untracked(() => shellFocus.set(null));
  });
}
/** `terminal on|off|new|split|close`, from the dev window's command file (`close` stops every plain terminal, unasked). */
export function terminalDev(arg: string) {
  if (arg === "off") belowOpen.set(false);
  else if (arg === "close") shells().forEach((t) => close(t, false));
  else if (arg === "new") newOne();
  else if (arg === "split") splitRight();
  else show();
}

/** The agent's terminal has the keys unless a plain one took them (a press, a new one) or the dock is busy. */
export const agentKeys = () => !(shellFocus() && terminalsShown()) && !renaming() && !closing() && !renamingAgent();
/** An agent's name is being typed (rail or tab); one whose tab closed meanwhile holds nothing. */
const renamingAgent = () => {
  const t = agentRenaming();
  return !!t && tabs().some((x) => x.id === t.id);
};

/** Where the dock draws `t`, and whether it is shown now. */
function boxOf(t: Tab): Rect {
  const top = shownTop();
  if (!top || !partner(top)) return shellArea();
  return t.id === top.id ? shellHalf("left") : shellHalf("right");
}
const shown = (t: Tab) => !screen() && terminalsShown() && (shownTop()?.id === t.id || partner(shownTop())?.id === t.id);

const LOOK = { fontFamily: ds.mono, fontSize: 13, lineHeight: 18 };
/** Every plain terminal, kept alive when hidden (laid out out of sight, as the agents' are). */
export function DockTerminals() {
  return (
    <Each of={shells()} key={(t: Tab) => t.id}>
      {(t: () => Tab) => (
        <AgentTerminal
          tab={t}
          box={() => boxOf(t())}
          unit={[1, 1]}
          look={LOOK}
          visible={() => shown(t())}
          focused={() => shellFocus() === t().id && !renaming() && !closing()}
          onInput={(data) => {
            shellFocus.set(t().id);
            if (t().status() !== "exited") return false;
            if (data === "\r") restart(t());
            return true;
          }}
        />
      )}
    </Each>
  );
}

/** The splitter between a split's two terminals. */
export function ShellSplitter() {
  return (
    <>
      {split() && shown(shownTop()!) ? (
        <View style={{ position: "absolute", left: shellHalf("left").x + shellHalf("left").w + GRIP + GRIP / 2, top: shellHalf("left").y, width: 1, height: shellHalf("left").h, backgroundColor: ds.hair }} />
      ) : null}
      {split() && shown(shownTop()!) ? (
        <Splitter
          axis="x"
          style={() => {
            const l = shellHalf("left");
            return { left: l.x + l.w + GRIP, top: l.y, width: GRIP, height: l.h };
          }}
          start={() => shellHalf("left").w}
          move={(w) => shellSplit.set(Math.max(0.2, Math.min(0.8, w / Math.max(1, shellArea().w - GRIP * 3))))}
        />
      ) : null}
    </>
  );
}

/** One entry of the row: the terminal's name (its split's too), exited or not, ✕; a double press renames it. */
function Entry(p: { t: () => Tab }) {
  const on = () => shownTop()?.id === p.t().id;
  const pair = () => partner(p.t());
  const exited = () => p.t().status() === "exited" || pair()?.status() === "exited";
  let last = 0;
  const press = () => {
    const now = Date.now();
    if (now - last < 400) renaming.set(p.t().id);
    last = now;
    shellShown.set(p.t().id);
    shellFocus.set(p.t().id);
  };
  return (
    <View
      onPress={press}
      hoverStyle={{ borderColor: on() ? ds.onRing : ds.hair2 }}
      // The board's chip (`.o-chip`): the shown one on the accent's tint and ring.
      style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 8, borderRadius: 11, borderWidth: 1, borderColor: on() ? ds.onRing : ds.hair, backgroundColor: on() ? palette.bgAc : palette.bar, cursor: "pointer", flexShrink: 0 }}
    >
      <Icon name="terminal" size={14} tone={on() ? "ink" : "d"} />
      {renaming() === p.t().id ? (
        <NameField name={p.t().name} label="The terminal's name" save={(name) => renameAgent(p.t(), name)} done={() => renaming.set(null)} style={{ width: 120 }} />
      ) : (
        <Text style={{ numberOfLines: 1, fontSize: 12, color: on() ? palette.ink : palette.d2 }}>{pair() ? `${p.t().name}  │  ${pair()!.name}` : p.t().name}</Text>
      )}
      {exited() ? <Text style={{ numberOfLines: 1, fontSize: 11, color: palette.at }}>exited · enter restarts</Text> : null}
      {/* 20 points: the board's bare 14-point ✕ in a box the dock's tests find it by. */}
      <View style={{ marginHorizontal: -3 }}>
        <IconButton icon="close" size={20} title="Close the terminal" onPress={() => close(pair() && shellFocus() === pair()!.id ? pair()! : p.t(), true)} />
      </View>
    </View>
  );
}

/** The Terminal tab's body above its terminals: the row of terminals with + and split, or why there is none. */
export function DockShells() {
  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      <View style={{ height: SHELL_ROW, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 6, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        {/* Ten terminals or more: the row scrolls sideways. */}
        <Scroll horizontal style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
            <Each of={tops()} key={(t: Tab) => t.id}>
              {(t: () => Tab) => <Entry t={t} />}
            </Each>
          </View>
        </Scroll>
        <IconButton icon="plus" size={24} title="New terminal" onPress={newOne} />
        <IconButton icon="split" size={24} active={split()} title={narrow() ? "Too narrow to split: widen the window past 900 points" : "Split right"} onPress={splitRight} />
      </View>
      {shells().length ? null : (
        <View style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 8, padding: 12 }}>
          {dockError() ? (
            <Text style={{ color: palette.er, textAlign: "center" }}>{`✗ ${dockError()}`}</Text>
          ) : opening() ? (
            <Muted>{`Starting ${SHELLS()[0][0] === "sh" ? "your shell" : SHELLS()[0][0]} in ${folder()}…`}</Muted>
          ) : (
            <Muted>{`No terminal open. One runs your shell in ${folder()}.`}</Muted>
          )}
          {opening() || params.nodeError ? null : <Button text="+ New terminal" onPress={newOne} />}
        </View>
      )}
      {shells().length && dockError() ? <Text style={{ numberOfLines: 1, paddingHorizontal: 10, color: palette.er }}>{`✗ ${dockError()}`}</Text> : null}
    </View>
  );
}

/** Closing a terminal whose shell still runs asks first; the views leave the screen while it is open. */
export function ShellDialogs() {
  return <>{closing() ? <ConfirmClose t={closing()!} /> : null}</>;
}
function ConfirmClose(p: { t: Tab }) {
  cleanup(overlay());
  const no = () => closing.set(null);
  const yes = () => close(p.t, false);
  cleanup(keymap.bind({ enter: yes }, { when: "notEditing" }));
  return (
    <Modal
      title={`Close ${p.t.name}?`}
      width={440}
      onClose={no}
      footer={[<Button text="Cancel" size="sm" onPress={no} />, <Button text="Close the terminal" kind="danger" size="sm" onPress={yes} />]}
    >
      <Text style={{ color: palette.d2 }}>Its shell is still running. Closing it stops the shell and whatever runs in it.</Text>
      {/* The terminal is a real control: the dialog takes the keys from it. */}
      <View focusable autoFocus ref={(r: any) => [0, 50, 200].forEach((ms) => setTimeout(() => r?.focus?.(), ms))} style={{ width: 1, height: 1, opacity: 0 }} />
    </Modal>
  );
}
