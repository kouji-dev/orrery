// A pane (board `design/desktop/desktop.dc.html`, `play-stop`, `pane-menu`, `agent-session`, `repo-shell`): its card
// with its header (the switcher, what runs, where, what a waiting agent asked, the views that apply, Start / Continue
// / Stop, its menu, its close), the stopped placeholder, and its view panel on the right, one view at a time. The
// layout (`main.tsx`) gives each pane its box and draws a running session's terminal in it.
import { signal, Text, View } from "nsh";
import { AgentIcon, Icon, IconButton, Muted, ds, palette, type IconName } from "@getorrery/app/ui";
import { call, on, post } from "app/orrery.js";
import { LOCAL, active, alive, popup as popupKey, say, statusWord, tabs, viewFocus, type Tab, type ViewInfo } from "app/state.js";
import { EDGE, PANE_HEAD, belowOpen, belowViews, branchOf, buttonsOf, closePanel, dirOf, panelShownIn, panelView, panelWidth, runOf, tabViewsOf, togglePanel, viewOpen } from "./shell.js";
import { isChanges, shortDir } from "./arrange.js";
import { Dot, copyPath, launchers, loadLaunchers, popup, shellActs } from "./bits.js";
import { Note } from "./panes.js";
import { home, sessions } from "./sessions.js";
import { noteOf } from "./needs.js";
import { openFind, sizedElsewhere } from "app/terminal.js";
import { canContinue, continueLast, start, stateOf, stop } from "./lifecycle.js";
import { closePane, focusPane, focusedPane, paneToNewTab, splitPane, type DeskTab, type Pane } from "./tabs.js";
import { boxOf, headerDrag } from "./groups.js";
import { Mark, openSwitcher, switcherOn } from "./switcher.js";
import { Stopped } from "./stopped.js";
import type { Entry } from "./menus.js";

/** What a view counts (`setShared("count", n)`, the host tells the shell), by extension: shown on its button. */
const counts = signal<Record<string, number>>({});
const takeCount = (s: any) => s?.key === "count" && counts.update((m) => ({ ...m, [String(s.ext)]: Number(s.value) || 0 }));
on("view.shared", takeCount);
// What was counted before this shell started (a reload): the host kept it.
call<any[]>("viewShared").then((all) => (all ?? []).forEach(takeCount), () => undefined);

/** A view's icon on its button: the board's for Files, Changes and Review; a panel for any other. */
const ICON: Record<string, IconName> = { files: "folder-open", changes: "commit", "changes-rs": "commit", review: "chat" };
export const iconOf = (v: ViewInfo): IconName => ICON[v.ext] ?? "panel";

/** The session's directory, `~` for the home folder. */
export const whereOf = (t: Tab) => shortDir(dirOf(t), home());

/**
 * Opens the Changes view as the dialog over the window, on the session `t` (shown first, so the view follows it);
 * `path` picks that file in it. A second popup replaces the first.
 */
export function openChanges(key: string, t: Tab | undefined, path?: string) {
  const at = t ? tabs().indexOf(t) : -1;
  if (at >= 0 && at !== active()) active.set(at);
  post("viewProps", { key, props: path ? { path, at: Date.now() } : {} });
  popupKey.set(key);
  viewFocus.set(key);
  post("viewFocus", { key });
}
/** The Changes view that applies to `t` (installed, shown, the session in a repository), if any. */
export const changesFor = (t: Tab | undefined) => (t ? fileChanges(buttonsOf(t)) : undefined);
/** The Changes view a file goes to: the one that takes a path and shows its diff, another only when it is the only one. */
export const fileChanges = <V extends { ext: string }>(vs: V[]) => vs.find((v) => v.ext === "changes") ?? vs.find(isChanges);

// ── A session as the views see it, running or not ───────────────────────────────────────────────────────────

const standIns = new Map<string, Tab>();
/**
 * The terminal of `session` while it has one; else a stand-in with its name and directory, so its views, its branch
 * and its panel read the same whether it runs or not.
 */
export function sessionTab(session: string): Tab {
  // The running one first: an ended terminal of the same name (kept by an older build) must not hide it.
  const mine = tabs().filter((t) => t.kind !== "view" && t.name === session);
  const live = mine.find((t) => t.kind === "orrery" || alive(t.status())) ?? mine[0];
  if (live) return live;
  let t = standIns.get(session);
  if (!t) {
    const s = sessions().find((x) => x.name === session);
    t = { id: `session:${session}`, terminal: "", kind: "agent", name: session, command: "", cwd: s?.dir ?? "", machine: s?.machine ?? LOCAL, status: signal("exited"), gen: signal(0) } as Tab;
    standIns.set(session, t);
  }
  return t;
}

// ── The header (`.ss-phdr`, 28 high) ────────────────────────────────────────────────────────────────────────

/** A view's button in the header (`.ss-hb`, 24 high): `on` while its panel is open; its count after the title. */
function ViewButton(p: { view: ViewInfo; on: boolean; count?: number; onPress: () => void }) {
  return (
    <View
      tooltip={isChanges(p.view) ? "Opens the session's changes" : `${p.view.title} beside the session`}
      accessibilityLabel={p.view.title}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: palette.chip }}
      style={{ height: 24, minWidth: 24, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 5, paddingHorizontal: 6, borderRadius: 5, borderWidth: 1, borderColor: p.on ? ds.hair : "transparent", backgroundColor: p.on ? palette.chip : "transparent", cursor: "pointer", flexShrink: 0 }}
    >
      <Icon name={iconOf(p.view)} size={13} tone={p.on ? "ac" : "d"} />
      <Text style={{ numberOfLines: 1, fontSize: 12, color: p.on ? palette.ink : palette.d }}>{p.view.title}</Text>
      {p.count ? (
        <View style={{ minWidth: 16, height: 16, paddingHorizontal: 5, borderRadius: 8, backgroundColor: ds.hover, alignItems: "center", justifyContent: "center" }}>
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{`${p.count}`}</Text>
        </View>
      ) : null}
    </View>
  );
}
const Rule = () => <View style={{ width: 1, height: 16, marginHorizontal: 2, backgroundColor: ds.hair, flexShrink: 0 }} />;

/** The agent's chip (only when the session runs one): its launcher's mark, its title, its model, its state. */
function AgentChip(p: { t: () => Tab; run: () => string }) {
  loadLaunchers();
  const l = () => launchers().find((x) => x.id === p.run());
  const words = () => [l()?.title ?? p.run(), p.t().model, statusWord(p.t().status())].filter(Boolean).join(" · ");
  return (
    <View style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 7, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, flexShrink: 1, minWidth: 0, maxWidth: 260 }}>
      <Dot status={p.t().status()} size={6} />
      <AgentIcon brand={p.run()} label={l()?.title ?? p.run()} dim={!alive(p.t().status())} glyph={l()?.glyph ?? "·"} color={l()?.color ?? undefined} size={14} />
      <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d2 }}>{words()}</Text>
    </View>
  );
}

/** The switcher's button (`.ss-sw`): the session's mark and name, a chevron; a press opens the switcher under it. */
function SwitchButton(p: { pane: () => Pane; open: () => boolean; onPress: (e?: any) => void }) {
  const s = () => sessions().find((x) => x.name === p.pane().session) ?? { name: p.pane().session };
  return (
    <View
      tooltip="Show another session in this pane"
      accessibilityLabel={`Pane ${p.pane().session}`}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: ds.elevHover, borderColor: ds.hair }}
      focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }}
      style={{ height: 24, maxWidth: 240, marginLeft: -4, paddingLeft: 4, paddingRight: 6, flexDirection: "row", alignItems: "center", gap: 6, borderRadius: 5, borderWidth: 1, borderColor: p.open() ? ds.hair : "transparent", backgroundColor: p.open() ? ds.elevHover : "transparent", cursor: "pointer", flexShrink: 1, minWidth: 0 }}
    >
      <Mark s={s} />
      <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: stateOf(p.pane().session) === "stopped" ? palette.d2 : palette.ink }}>{p.pane().session}</Text>
      <Icon name="chevron-down" size={11} tone="d" />
    </View>
  );
}

/** The pane's … menu (`pane-menu`): split, swap, move to a tab; the tab views that apply to its session; reveal or copy its directory; Start, Continue or Stop by its state; close. */
function paneMenu(pane: Pane, swap: () => void, e?: any) {
  const st = stateOf(pane.session);
  const tabViews = tabViewsOf(sessionTab(pane.session));
  const items: Entry[] = [
    { id: "split-right", label: "Split right", icon: "columns" },
    { id: "split-down", label: "Split down", icon: "split-row" },
    { id: "swap", label: "Swap with…", icon: "refresh" },
    { id: "to-tab", label: "Move to a new tab", icon: "external" },
    ...(tabViews.length ? [{ id: "views", label: "Open view", icon: "panel", sub: tabViews.map((v) => ({ id: `view:${v.key}`, label: v.title, icon: iconOf(v) })) }] : []),
    "sep",
    { id: "reveal", label: "Reveal in file manager", icon: "folder-open" },
    { id: "copy-path", label: "Copy path", icon: "copy" },
    ...(st === "stopped" ? [] : [{ id: "find", label: "Find in terminal", icon: "search" }]),
    "sep",
    ...(st === "stopped"
      ? [{ id: "start", label: "Start session", icon: "play" }, ...(canContinue(pane.session) ? [{ id: "continue", label: "Continue last conversation", icon: "history" }] : [])]
      : [{ id: "stop", label: "Stop session", icon: "stop", danger: true }]),
    { id: "close", label: "Close pane", icon: "close" },
  ];
  const acts: Record<string, () => void> = {
    "split-right": () => splitPane(pane.id, "row"),
    "split-down": () => splitPane(pane.id, "column"),
    swap,
    "to-tab": () => paneToNewTab(pane.id),
    start: () => void start(pane.session),
    continue: () => void continueLast(pane.session),
    stop: () => void stop(pane.session),
    close: () => closePane(pane.id),
    find: () => {
      focusPane(pane.id);
      openFind(sessionTab(pane.session));
    },
    // The session's directory. The host reveals inside the focused session's folder: this pane is focused first.
    reveal: () => {
      focusPane(pane.id);
      // shortcut: waits 50 ms for the focus to reach the host; a stopped session has no terminal to focus, so the host refuses with its fix.
      setTimeout(() => {
        const tell = (r: { ok: boolean; refused?: { why: string; fix: string }; error?: string }) => r.ok || say(`✗ ${r.refused ? `${r.refused.why}: ${r.refused.fix}` : r.error}`);
        if (!shellActs.ask) return say("✗ It did not run: show the sidebar once (the bar's Sidebar button), then try again");
        const now = shellActs.ask("", "reveal", [dirOf(sessionTab(pane.session))], tell);
        if (now) tell(now);
      }, 50);
    },
    "copy-path": () => copyPath(shellActs.ask, dirOf(sessionTab(pane.session))),
  };
  // A view opened from here reads this session: it takes the focus first.
  const openView = (key: string) => (focusPane(pane.id), viewOpen.open?.(key));
  popup(items, (id) => (id.startsWith("view:") ? openView(id.slice(5)) : acts[id]?.()), e, { w: 24, h: 24 });
}

/** A pane's header: the switcher, what runs, where, the note; the views; Start / Continue / Stop; …; ✕. */
function PaneHead(p: { pane: () => Pane; t: () => Tab; openSw: (e?: any) => void }) {
  const t = p.t;
  const name = () => p.pane().session;
  const focused = () => focusedPane() === p.pane().id;
  const st = () => stateOf(name());
  const press = (v: ViewInfo) => {
    focusPane(p.pane().id);
    if (isChanges(v)) return openChanges(v.key, tabs().includes(t()) ? t() : undefined);
    togglePanel(t(), v.key);
  };
  const where = () => {
    const b = branchOf(t());
    return b ? `${whereOf(t())} · ${b}` : whereOf(t());
  };
  return (
    <View
      {...headerDrag(() => p.pane().id)}
      onPress={() => focusPane(p.pane().id)}
      focusable={false}
      style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 8, paddingRight: 2, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0, overflow: "hidden" }}
    >
      {/* The name and where it is give way first: the buttons never sit over them in a narrow pane. */}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexGrow: 1, flexBasis: 0, minWidth: 0, overflow: "hidden" }}>
        <SwitchButton pane={p.pane} open={() => switcherOn(p.pane().id)} onPress={p.openSw} />
        {runOf(t()) ? <AgentChip t={t} run={() => runOf(t())!} /> : null}
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{where()}</Text>
        {noteOf(t()) ? (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 5, flexShrink: 1, minWidth: 0, overflow: "hidden" }}>
            <Icon name="bell" size={12} tone="ac" />
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.ac }}>{noteOf(t())}</Text>
          </View>
        ) : null}
        {/* Another client decided the terminal's size: its grid is drawn as it is, until the person types here. */}
        {sizedElsewhere()[t().id] ? <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>sized by another client</Text> : null}
      </View>
      {buttonsOf(t()).map((v) => (
        // A count is what the view counts for the focused pane's session: the others show none.
        <ViewButton view={v} on={panelView(t())?.key === v.key} count={focused() ? counts()[v.ext] : undefined} onPress={() => press(v)} />
      ))}
      {buttonsOf(t()).length ? <Rule /> : null}
      {/* Only while a view is placed below: the pane has nothing else to show. */}
      {belowViews().length ? <IconButton icon="panel" size={24} title={belowOpen() ? "Hide the bottom pane" : "Show the bottom pane"} label={belowOpen() ? "Hide the bottom pane" : "Show the bottom pane"} active={belowOpen()} onPress={() => belowOpen.update((v) => !v)} /> : null}
      {st() === "stopped" ? <IconButton icon="play" size={24} kind="primary" title="Start session" label="Start session" onPress={() => void start(name())} /> : null}
      {st() === "stopped" && canContinue(name()) ? <IconButton icon="history" size={24} title="Continue the last conversation" label="Continue the last conversation" onPress={() => void continueLast(name())} /> : null}
      {st() !== "stopped" ? <IconButton icon="stop" size={24} kind="danger" title="Stop session" label="Stop session" onPress={() => void stop(name())} /> : null}
      <IconButton icon="more" size={24} title="Pane actions" label="Pane actions" onPress={(e?: any) => paneMenu(p.pane(), () => p.openSw(), e)} />
      <IconButton icon="close" size={24} title="Close pane · the session keeps running" label="Close pane" onPress={() => closePane(p.pane().id)} />
    </View>
  );
}

/** A session's panel, right of its terminal: the view's title row with ✕, the view under it (the host draws it). */
function Panel(p: { t: () => Tab }) {
  const v = () => panelView(p.t());
  const here = () => panelShownIn(p.t());
  const title = () => (v()?.ext === "files" ? whereOf(p.t()) : (v()?.title ?? ""));
  return (
    <View style={{ position: "absolute", right: 0, top: PANE_HEAD, bottom: 0, width: panelWidth(p.t()), flexDirection: "row", backgroundColor: ds.panel }}>
      <View style={{ width: 4, borderLeftWidth: 1, borderColor: ds.hair, flexShrink: 0 }} />
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
        {/* `.ss-fhdr`: 28 high, its ✕ a 24-point press area. */}
        <View style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 10, paddingRight: 2, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
          <Icon name={v() ? iconOf(v()!) : "panel"} size={13} tone="d" />
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontFamily: v()?.ext === "files" ? ds.mono : ds.ui, fontSize: 12, color: palette.d }}>{title()}</Text>
          <IconButton icon="close" size={24} title="Close the panel" onPress={() => closePanel(p.t())} />
        </View>
        {here() ? <Note view={here} /> : (
          <View style={{ padding: 14 }}>
            <Muted>{`${v()?.title} is open beside another session: a view shows in one pane at a time.`}</Muted>
          </View>
        )}
      </View>
    </View>
  );
}

const val = <T,>(x: T | (() => T)): T => (typeof x === "function" ? (x as () => T)() : x);

/**
 * One pane, filling the box the layout gives it: its card (the accent's ring on the focused pane of a group), its
 * header, the placeholder while its session is stopped, and its panel. The layout draws a running session's terminal
 * under the header, left of the panel, then the switcher and the drop zones over it (`SwitcherHost`, `DropZones`).
 */
export function SessionPane(p: { pane: Pane | (() => Pane); tab: DeskTab | (() => DeskTab) }) {
  const pane = () => val(p.pane);
  const tab = () => val(p.tab);
  const t = () => sessionTab(pane().session);
  const group = () => tab().panes.length > 1;
  const ring = () => (group() && focusedPane() === pane().id ? palette.pri : ds.hair);
  // Under the switcher's button (the header's left), or where the pane is when it is not laid out yet.
  const swAt = () => {
    const b = boxOf(pane().id);
    return b ? { x: b.x + 4, y: b.y + 2, w: 200, h: 24 } : { x: 0, y: 0 };
  };
  const openSw = (e?: any) => {
    const pp = e?.pagePosition;
    const pos = e?.position;
    openSwitcher(pane().id, pp && pos ? { x: pp.x - pos.x, y: pp.y - pos.y, w: 200, h: 24 } : swAt());
  };
  return (
    // Every pane is a card (`.ss-pane`).
    <View
      style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, flexDirection: "column", backgroundColor: ds.bg, borderRadius: 8, borderWidth: EDGE, borderColor: ring(), overflow: "hidden" }}
    >
      <PaneHead pane={pane} t={t} openSw={openSw} />
      {stateOf(pane().session) === "stopped" ? (
        <View style={{ position: "absolute", left: 0, top: PANE_HEAD, bottom: 0, right: panelView(t()) ? panelWidth(t()) : 0, flexDirection: "column" }}>
          <Stopped session={() => pane().session} where={() => whereOf(t())} />
        </View>
      ) : null}
      {panelView(t()) ? <Panel t={t} /> : null}
    </View>
  );
}
