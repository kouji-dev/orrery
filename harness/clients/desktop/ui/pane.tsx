// A pane (board `design/desktop/desktop.dc.html`, `play-stop`, `pane-menu`, `agent-session`, `repo-shell`): its card
// with its header (the switcher, where, what a waiting agent asked, the views that apply, Start / Continue
// / Stop, its menu, its close), the stopped placeholder, and its view panel on the right, one view at a time. The
// layout (`main.tsx`) gives each pane its box and draws a running session's terminal in it.
import { Text, View } from "nsh";
import { Badge, Icon, IconButton, Muted, cutMiddle, ds, focusRing, palette, type IconName, tip, fs, radius } from "@getorrery/app/ui";
import { explain, post } from "app/orrery.js";
import { LOCAL, active, popup as popupKey, say, tabs, viewFocus, type Tab, type ViewInfo } from "app/state.js";
import { EDGE, PANE_HEAD, belowOpen, belowViews, branchOf, buttonsOf, closePanel, dirOf, panelShownIn, panelView, panelWidth, repoOf, runOf, tabViewsOf, togglePanel, viewOpen } from "./shell.js";
import { Actions } from "./ext-pane.js";
import { isChanges, shortDir, viewIcon } from "./arrange.js";
import { NameField, copyPath, launchers, loadLaunchers, popup, shellActs } from "./bits.js";
import { Note } from "./panes.js";
import { home, sessions } from "./sessions.js";
import { noteOf } from "./needs.js";
import { liningSession, sessionAccount, sessionLine, sessionWriter, typeLine } from "./session-menu.js";
import { reconnect } from "app/machines.js";
import { openFind, sizedElsewhere } from "app/terminal.js";
import { awayOf, canContinue, continueLast, start, stateOf, stop } from "./lifecycle.js";
import { closePane, dialogOn, focusPane, focusedPane, paneToNewTab, splitPane, type DeskTab, type Pane } from "./tabs.js";
import { boxOf, headerDrag } from "./groups.js";
import { Mark, openSwitcher, switcherOn } from "./switcher.js";
import { Stopped } from "./stopped.js";
import { StatusMark, statusHint } from "./status-mark.js";
import { runEntries, type Entry } from "./menus.js";
import { CommentsButton } from "./comments.js";

/** A view's icon on its button, its tab and the pane switcher (`viewIcon`). */
export const iconOf = (v: ViewInfo): IconName => viewIcon(v) as IconName;

/** The session's directory, `~` for the home folder. */
export const whereOf = (t: Tab) => shortDir(dirOf(t), home());

/**
 * Opens the Changes view as the dialog over the window, on the session `t` (shown first, so the view follows it);
 * `path` picks that file in it. A second popup replaces the first.
 */
export function openChanges(key: string, t: Tab | undefined, path?: string) {
  const at = t ? tabs().indexOf(t) : -1;
  if (at >= 0 && at !== active()) active.set(at);
  // `at` each time: the view reads git again on every opening, and picks `path` when one is handed over.
  post("viewProps", { key, props: path ? { path, at: Date.now() } : { at: Date.now() } });
  dialogOn(key, t && t.kind !== "view" ? t.name : undefined);
  popupKey.set(key);
  viewFocus.set(key);
  post("viewFocus", { key });
}
/** The Changes view that applies to `t` (installed, shown, the session in a repository), if any. */
export const changesFor = (t: Tab | undefined) => (t ? fileChanges(buttonsOf(t)) : undefined);
/** The Changes view a file goes to: the one that takes a path and shows its diff, another only when it is the only one. */
export const fileChanges = <V extends { ext: string }>(vs: V[]) => vs.find((v) => v.ext === "changes") ?? vs.find(isChanges);

// ── A session as the views see it, running or not ───────────────────────────────────────────────────────────

export { sessionTab } from "./shell.js";
import { sessionTab } from "./shell.js";

// ── The header (`.ss-phdr`, 28 high) ────────────────────────────────────────────────────────────────────────

/** A view's button in the header (`.ss-hb`, 24 high): `on` while its panel is open; its state after the title (`status`). */
function ViewButton(p: { view: ViewInfo; on: boolean; status: boolean; onPress: () => void }) {
  return (
    <View
      tooltip={tip(isChanges(p.view) ? "Opens the session's changes" : `${p.view.title} beside the session`)}
      accessibilityLabel={p.view.title}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: palette.chip }}
      focusVisibleStyle={focusRing()}
      style={{ height: 24, minWidth: 24, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 5, paddingHorizontal: 6, borderRadius: radius.sm, borderWidth: 1, borderColor: p.on ? ds.hair : "transparent", backgroundColor: p.on ? palette.chip : "transparent", cursor: "pointer", flexShrink: 0 }}
    >
      <Icon name={iconOf(p.view)} size={13} tone={p.on ? "ac" : "d"} />
      <Text style={{ numberOfLines: 1, fontSize: fs.badge, color: p.on ? palette.ink : palette.d }}>{p.view.title}</Text>
      {/* Shown: its panel open, or its dialog (Changes). */}
      {p.status ? <StatusMark view={p.view.key} shown={p.on || popupKey() === p.view.key} /> : null}
    </View>
  );
}
const Rule = () => <View style={{ width: 1, height: 16, marginHorizontal: 2, backgroundColor: ds.hair, flexShrink: 0 }} />;

/** The switcher's button (`.ss-sw`): the session's mark and name, a chevron; a press opens the switcher under it. */
function SwitchButton(p: { pane: () => Pane; open: () => boolean; onPress: (e?: any) => void }) {
  const s = () => sessions().find((x) => x.name === p.pane().session) ?? { name: p.pane().session };
  return (
    <View
      tooltip={tip("Show another session in this pane")}
      accessibilityLabel={`Pane ${p.pane().session}`}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: ds.elevHover, borderColor: ds.hair }}
      focusVisibleStyle={focusRing()}
      style={{ height: 24, maxWidth: 240, marginLeft: -4, paddingLeft: 4, paddingRight: 6, flexDirection: "row", alignItems: "center", gap: 6, borderRadius: radius.sm, borderWidth: 1, borderColor: p.open() ? ds.hair : "transparent", backgroundColor: p.open() ? ds.elevHover : "transparent", cursor: "pointer", flexShrink: 1, minWidth: 0 }}
    >
      <Mark s={s} />
      <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: fs.meta, fontWeight: "600", color: stateOf(p.pane().session) === "stopped" ? palette.d2 : palette.ink }}>{p.pane().session}</Text>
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
    ...(tabViews.length ? [{ id: "views", label: "Open view", icon: "panel", sub: tabViews.map((v) => ({ id: `view:${v.key}`, label: v.title, icon: iconOf(v), keys: statusHint(v.key) })) }] : []),
    "sep",
    { id: "reveal", label: "Reveal in file manager", icon: "folder-open" },
    { id: "copy-path", label: "Copy path", icon: "copy" },
    ...(st === "stopped" ? [] : [{ id: "find", label: "Find in terminal", icon: "search" }]),
    "sep",
    ...runEntries({ stopped: st === "stopped", canContinue: canContinue(pane.session), away: awayOf(pane.session)?.name }),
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
    reconnect: () => {
      // Back since the menu opened: nothing to do.
      const away = awayOf(pane.session);
      if (away) reconnect(away.name);
    },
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
        const tell = (r: { ok: boolean; refused?: { why: string; fix: string }; error?: string }) => r.ok || say(`✗ ${explain(r)}`);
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

/** Panes of a machine that is away: under `TIGHT` points wide only the name, the tag and Reconnect; under `BARE` the tag is one word. */
const [TIGHT, BARE] = [560, 420];

/** A pane's header: the switcher, where, its line, the note; the views; Start / Continue / Stop; …; ✕. */
function PaneHead(p: { pane: () => Pane; t: () => Tab; openSw: (e?: any) => void }) {
  const t = p.t;
  const name = () => p.pane().session;
  const focused = () => focusedPane() === p.pane().id;
  const st = () => stateOf(name());
  /** Its machine, while it is not connected: Reconnect is what can be done, in place of Start, Continue and Stop. */
  const away = () => awayOf(name());
  /** This wide while it is away (Infinity: it is not). Its name and the tag come first: under `TIGHT` the views' and extensions' buttons and the account step aside.
   *  The rest shrinks by such weights that the name loses no part of a point, which would cut it with "…". */
  const room = () => (away() ? (boxOf(p.pane().id)?.w ?? Infinity) : Infinity);
  const press = (v: ViewInfo) => {
    focusPane(p.pane().id);
    if (isChanges(v)) return openChanges(v.key, tabs().includes(t()) ? t() : undefined);
    togglePanel(t(), v.key);
  };
  const where = () => {
    const b = branchOf(t());
    return b ? `${whereOf(t())} · ${b}` : whereOf(t());
  };
  // The session's line, or the field it is typed in (the session menu's Description…): both take the room before where it is.
  const line = () => sessionLine(name());
  const lining = () => liningSession() === name();
  const account = () => sessionAccount(name());
  const typed = (text: string) => {
    const s = sessions().find((x) => x.name === name());
    return typeLine({ session: s?.id }, s?.line ?? "", text);
  };
  // What runs in it: its agent by its launcher's title, then the model and effort it was started with, when the app
  // picked them (this start only: a restart forgets both, and the agent then stands alone). A shell: nothing.
  const runs = () => {
    const run = runOf(t());
    if (!run) return "";
    loadLaunchers();
    return [launchers().find((l) => l.id === run)?.title ?? run, t().model, t().effort].filter(Boolean).join(" · ");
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
        {away() ? (
          <View
            tooltip={tip([`${away()!.name} is not connected. ${st() === "stopped" ? `${name()} starts there once it is.` : "This is its last screen: what you type does not reach it."}`, away()!.error].filter(Boolean).join("\n"))}
            accessibilityLabel={`${away()!.name} not connected`}
            style={{ flexShrink: 0 }}
          >
            <Badge text={room() < BARE ? "away" : `${cutMiddle(away()!.name, 12)} not connected`} tint="at" />
          </View>
        ) : null}
        {/* Which account pays: never cut before the path and the agent, and it says what the running process has. */}
        {account().name && room() >= TIGHT ? (
          <View tooltip={tip(account().tip)} accessibilityLabel={`Account ${account().name}`} style={{ flexShrink: 0, maxWidth: 140, overflow: "hidden" }}>
            <Badge text={cutMiddle(account().name, 18)} tint="d" />
          </View>
        ) : null}
        <Text style={{ numberOfLines: 1, flexShrink: away() ? 1e5 : line() || lining() ? 100 : 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: palette.d }} tooltip={tip(cutMiddle(where(), 48) === where() && !line() ? undefined : where())}>{cutMiddle(where(), 48)}</Text>
        {lining() ? (
          <NameField name={sessions().find((x) => x.name === name())?.line ?? ""} label="The session's description" save={typed} done={() => liningSession.set(null)} style={{ flexGrow: 1, flexBasis: 0, minWidth: 80 }} />
        ) : line() ? (
          <Text tooltip={tip([line(), sessionWriter(name())].filter(Boolean).join("\n"))} style={{ numberOfLines: 1, flexShrink: away() ? 1e4 : 10, minWidth: 0, fontSize: fs.badge, color: palette.d2 }}>{line()}</Text>
        ) : null}
        {/* Cut first in a narrow pane, then where it is, its line, and last the note and the name: each says the whole of itself in its tooltip. */}
        {runs() ? <Text tooltip={tip(runs())} style={{ numberOfLines: 1, flexShrink: away() ? 1e6 : 1000, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: palette.d }}>{runs()}</Text> : null}
        {noteOf(t()) ? (
          <View tooltip={tip(noteOf(t()))} style={{ flexDirection: "row", alignItems: "center", gap: 5, flexShrink: away() ? 1e4 : 1, minWidth: 0, overflow: "hidden" }}>
            <Icon name="bell" size={12} tone="ac" />
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: fs.badge, color: palette.ac }}>{noteOf(t())}</Text>
          </View>
        ) : null}
        {/* Another client decided the terminal's size: its grid is drawn as it is, until the person types here. */}
        {sizedElsewhere()[t().id] && !away() ? <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: fs.badge, color: palette.d }}>sized by another client</Text> : null}
      </View>
      <CommentsButton session={() => sessions().find((x) => x.name === name())?.id} />
      {(room() < TIGHT ? [] : buttonsOf(t())).map((v) => (
        // A view's state is of the focused pane's session (the view follows it): the others show none.
        <ViewButton view={v} on={panelView(t())?.key === v.key} status={focused()} onPress={() => press(v)} />
      ))}
      {/* Extensions' buttons for a terminal (decision 0184 §7), by their `when`; the pane is focused first, so the command reads this session. */}
      {/* A page beside this session (decision 0178) is the Browser extension's globe among them (0184 §9). */}
      {room() < TIGHT ? null : <Actions on={() => "pane:terminal"} facts={() => ({ running: st() !== "stopped", agent: !!runOf(t()), repo: !!repoOf(t()) })} pane={() => p.pane().id} />}
      <Rule />
      {/* Only while a view is placed below: the pane has nothing else to show. */}
      {belowViews().length ? <IconButton icon="panel" size="sm" title={belowOpen() ? "Hide the bottom pane" : "Show the bottom pane"} label={belowOpen() ? "Hide the bottom pane" : "Show the bottom pane"} active={belowOpen()} onPress={() => belowOpen.update((v) => !v)} /> : null}
      {away() ? <IconButton icon="refresh" size="sm" kind="primary" title={`Reconnect ${away()!.name}`} label={`Reconnect ${away()!.name}`} busy={away()!.state === "connecting"} onPress={() => reconnect(away()!.name)} /> : null}
      {st() === "stopped" && !away() ? <IconButton icon="play" size="sm" kind="primary" title="Start session" label="Start session" onPress={() => void start(name())} /> : null}
      {st() === "stopped" && !away() && canContinue(name()) ? <IconButton icon="history" size="sm" title="Continue the last conversation" label="Continue the last conversation" onPress={() => void continueLast(name())} /> : null}
      {st() !== "stopped" && !away() ? <IconButton icon="stop" size="sm" kind="danger" title="Stop session" label="Stop session" onPress={() => void stop(name())} /> : null}
      <IconButton icon="more" size="sm" title="Pane actions" label="Pane actions" onPress={(e?: any) => paneMenu(p.pane(), () => p.openSw(), e)} />
      <IconButton icon="close" size="sm" title="Close pane · the session keeps running" label="Close pane" onPress={() => closePane(p.pane().id)} />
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
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontFamily: v()?.ext === "files" ? ds.mono : ds.ui, fontSize: fs.badge, color: palette.d }}>{title()}</Text>
          <IconButton icon="close" size="sm" title="Close the panel" onPress={() => closePanel(p.t())} />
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
      style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, flexDirection: "column", backgroundColor: ds.bg, borderRadius: radius.md, borderWidth: EDGE, borderColor: ring(), overflow: "hidden" }}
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
