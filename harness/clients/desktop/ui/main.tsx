// The desktop shell (decision 0163, plan 58): the boards' window (`design/ade/ade.dc.html`) over the app's own
// logic. It draws; `app/wiring.js` does everything else, as for the terminal's shell.
import * as nsh from "nsh";
import { computed, effect, mount, signal, untracked, Text, View } from "nsh";
import { Button, Icon, ds, look, palette, setLook, windowText, fs, radius } from "@getorrery/app/ui";
import { ask, call, explain, on, params, post, request } from "app/orrery.js";
import { onChange } from "app/changed.js";
import { isKey, isShell } from "app/sgr.js";
import { LOCAL, PLAIN, active, current, machines, say, popup, screen, sizes, tabs, views, type Screen, type Tab, type ViewInfo } from "app/state.js";
import { done as saveLayout } from "app/layout.js";
import { closeTab, focusExtra, openAgent, renaming, type Launcher } from "app/panels.js";
import { AgentTerminal } from "app/terminal.js";
import { wire } from "app/wiring.js";
import { OrreryTab } from "app/catalog/index.js";
import { GRIP, H, TOP, W, belowOpen, body, bodyOf, paneIdOf, paneSize, setPaneSize, shownDesk, splitters, watchFocus, branchOf, centre, queueOpen, footerBlocks, innerOf, overlays, panelView, panelW, panelWidth, panes, placeFront, popupFrame, railFull, railOpen, railTab, railW, belowH, runOf, loadMode, sessionOf, setMode, sideOpen, termBox, terminalSize, toSize, toggleSplit, togglePanel, viewBlocks, viewOpen, mode } from "./shell.js";
import { Confirm, Splitter, keptBehind, loadSessions, question } from "./bits.js";
import { TopBar } from "./topbar.js";
import { Rail } from "./rail.js";
import { sidebarBlocks } from "./sidebar.js";
import { Strip } from "./strip.js";
import { Empty, PaneLayers, Panes, changesFor, fileChanges, openChanges, sayRestored } from "./session.js";
import { BelowPane, PopupFrame } from "./panes.js";
import { paneKind, type Pane } from "./arrange.js";
import { openWebPage, watchExtPanes } from "./ext-pane.js";
import { StatusBar, offerContinue, watchNotices, watchTrust } from "./statusbar.js";
import { Feedback, feedbackOpen } from "./feedback-dialog.js";
import { SkillsFirstStart } from "./skills.js";
import { NeedsQueue, watchQueue } from "./needs.js";
import { UpdatePopup, updateOffered, watchUpdates } from "./update.js";
import { openChangelog } from "./screens/changelog.js";
import { runOwn, watchKeys } from "./keybind.js";
import { Screens, watchScreens } from "./screens.js";
import { act, draft, sessions } from "./sessions.js";
import { remove } from "./lifecycle.js";
import { watchWritten } from "./session-menu.js";
import { ThreadsHost } from "./comments.js";
import { watchThreads } from "./thread-store.js";
import { viewKeyOf } from "./arrange.js";
import { askBeforeQuit, closePane, closeTab as closeDeskTab, focusPane, focusedPane, inPlace, liveTabs, loadTabs, openSession, paneHooks, sessionFront, shownFolder, viewSessionOf, watchTabs } from "./tabs.js";
import { sessionTab } from "./pane.js";
import { boot, bootMinMs, noBoot, nodeReady, quit, restoreFrom } from "./boot.js";
import { WinButtons } from "./winbuttons.js";
import { Boot } from "./boot-screen.js";
import { restartNow, watchHeal } from "./heal.js";
import { tween } from "./shell.js";
import { watchConfig } from "./config-sync.js";
import { watchFeedbackAsks } from "./feedback-ask.js";
import { keyed, watchSessionActions } from "./session-actions.js";
// Commands' Stop all agents and Run all (`pause`, `run-all`) register with the shell there.
import "./pause.js";

/** The boot screen is over the shell (it fades out once `boot()` is ready): the views' windows stay hidden under it. */
const covered = signal(true);
/** The hand-over's fade, in milliseconds (none with reduced motion: `tween` lands at once). */
const HANDOVER_MS = 320;

/** The focused pane is no terminal (a web page, an extension's pane): it has the keyboard, no terminal beside it. */
const webFocused = () => {
  const p = shownDesk()?.panes.find((x) => x.id === focusedPane());
  return !!p && paneKind(p) !== "terminal";
};
/** An agent's name is being typed (rail or tab): its terminal gives up the keys. One whose tab closed holds nothing. */
const agentKeys = () => {
  const t = renaming();
  return !t || !tabs().some((x) => x.id === t.id);
};

/** The agents' terminals: 13-point mono, 17 points a row (`--desk-term-lh`). */
// The terminals keep the font they were sized on: JetBrains Mono (bundled since, `ds.mono`'s first name) has a
// wider cell, which would change every terminal's columns.
// One family on Windows, never a stack: nsh 0.6.1 sizes the cells with its canvas measure, which hands DirectWrite the
// whole stack as one name (not found: another font's advance), while the text takes the stack's first installed family,
// so the caret drifted right of the text by a tenth of a point a column.
// shortcut: a Windows without Cascadia Mono (Windows 10 before Windows Terminal) draws in the UI font; upgrade when
// nsh's canvas measure resolves a stack.
const TERMINAL_LOOK = {
  // The same on a Mac (Menlo is on every one): the stack put the caret further from the text with every column.
  fontFamily: ({ windows: "Cascadia Mono", macos: "Menlo" } as Record<string, string>)[String((nsh as any).platform?.os ?? "")] ?? "monospace",
  fontSize: 13,
  lineHeight: 17,
};
/** The folder in front has no tab open (others may): the way to start a session in it. */
function FolderEmpty() {
  const start = () => {
    draft.set({ folder: untracked(sessionFront) ?? undefined });
    screen.set("new-agent");
  };
  return (
    <View style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 8, width: centre().w, paddingHorizontal: 24 }}>
      <View style={{ width: 40, height: 40, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
        <Icon name="folder" size={18} tone="d2" />
      </View>
      <Text style={{ fontSize: fs.body, fontWeight: "600", color: palette.ink }}>No session open in this folder</Text>
      <Text style={{ color: palette.d, textAlign: "center", maxWidth: 360 }}>{`Open one from the list at the start of the strip above, or start a new one in ${shownFolder() ?? "it"}.`}</Text>
      <View style={{ marginTop: 6 }}>
        <Button text="New session…" icon="plus" kind="primary" onPress={start} />
      </View>
    </View>
  );
}

function App() {
  // Each machine's node is told the folders of the sessions held on it, so a view reads a stopped session's folder
  // as it reads a running one's (the node's `sessions.folders`). An older node refuses the request: nothing changes there.
  // Sent when the sessions or a machine's state change. This computer's node is told again by the host each time it is
  // reached (`Core::tell_folders`): the request is kept there, also when it is sent before there is a node.
  effect(() => {
    for (const m of machines()) {
      if (m.state !== "connected") continue;
      const folders = [...new Set(sessions().filter((s) => (s.machine ?? LOCAL) === m.name && s.dir).map((s) => s.dir!))];
      void ask(m.name, { t: "sessions.folders", from: "desktop", folders }).catch(() => undefined);
    }
  });
  // What a view is told of the focused session besides its tab (decision 0164 §6): what runs in it, its branch.
  focusExtra.shell = (t) => (sessionOf(t) ? runOf(t) === null : isShell(t.command));
  focusExtra.of = (t) => ({ run: runOf(t), branch: branchOf(t) || null });
  const terminalIn = (p: Pane | undefined) => (p?.session && paneKind(p) === "terminal" ? p.session : undefined);
  /** Each tab's pane whose session the views follow (its id: a rename keeps it). */
  const had = new Map<string, string>();
  focusExtra.stopped = () => {
    const d = shownDesk();
    // A view's tab reads the session it was opened on, running or not (UX A23): never another one's data.
    const on = d ? viewSessionOf(d.id) : undefined;
    if (on) return sessionTab(on);
    const ps = d?.panes ?? [];
    const p = ps.find((x) => x.id === focusedPane()) ?? ps[0];
    // A web or an extension pane is no session: the views keep the one they had in this tab, stopped or not.
    const of = (terminalIn(p) && p) || ps.find((x) => terminalIn(x) && x.id === had.get(d!.id)) || ps.find(terminalIn);
    for (const id of had.keys()) if (!liveTabs().some((x) => x.id === id)) had.delete(id);
    if (of) had.set(d!.id, of.id);
    const t = of ? sessionTab(of.session) : undefined;
    return t && !tabs().includes(t) ? t : undefined;
  };
  // Before `wire`: its focus post carries `desk` from the start, and a view's tabs call finds the desktop's panes.
  watchExtPanes();
  const wired = wire(terminalSize);
  const { closing, closePopup } = wired;
  // Quit asks first while a pane holds unsaved items (the app's runner knows no desk panes); the leader's q asks
  // through `quitGuard` (pause.ts).
  const runCommand = (what: string) => (what === "quit" ? askBeforeQuit(() => wired.runCommand(what)) : wired.runCommand(what));
  paneHooks.run = wired.runAsked;
  // After `wire`: the heal takes back the app's `node.lost` line while this window replaces the node (decision 0180).
  watchHeal();
  watchQueue();
  watchNotices();
  watchWritten();
  watchTrust();
  watchThreads();
  watchScreens();
  watchUpdates();
  watchConfig();
  watchFeedbackAsks();
  watchSessionActions(webFocused);
  loadMode();
  watchKeys(runCommand, wired.openView);
  viewOpen.open = wired.openView;
  loadSessions();
  // What was open last time (`[[tabs]]`), saved again as it changes; the focused pane drives the app's shown tab.
  watchTabs();
  const tabsRead = loadTabs();
  watchFocus();
  // A start that finds sessions running (the node kept them while the window was closed) says so, once.
  // The same list tells the boot screen which terminals it waits for (each one's first output: attached again).
  if (!params.nodeError)
    request<{ terminals?: { terminal?: string; name?: string; state?: string }[] }>({ t: "terminal.list" }).then(
      (r) => {
        const running = (r?.terminals ?? []).filter((x) => !String(x.name ?? "").startsWith(PLAIN) && x.state !== "exited");
        restoreFrom(running.map((x) => String(x.terminal ?? "")).filter(Boolean));
        sayRestored(running.length);
        // After a reboot: the stopped agent sessions offered in the footer, never started by themselves (UX A19).
        offerContinue(running.length, tabsRead);
      },
      () => restoreFrom([]),
    );
  else restoreFrom([]);
  // A changed file pressed in Files (`setShared("changes", { path })`): the Changes dialog on that file.
  on("view.shared", (s) => {
    if (s?.ext !== "files" || s?.key !== "changes") return;
    const t = current();
    const v = changesFor(t) ?? fileChanges(views());
    // No Changes view installed: a press on a changed file does nothing (a double press opens it).
    if (!v) return;
    openChanges(v.key, t, String(s.value?.path ?? ""));
  });
  // A pane's or a tab's close closes the view only (decision 0167): the session runs on. A file's tab goes alone.
  const close = (i: number) => {
    screen.set(null);
    const pane = paneIdOf(tabs()[i]);
    if (pane) return closePane(pane);
    const d = shownDesk();
    if (d && viewKeyOf(d) && tabs()[i]?.kind === "view") return closeDeskTab(d.id);
    closing.set(i);
    void closeTab(i, true);
  };

  // `--dev` only: a line written to the dev window's command file (docs: harness/docs/manual-testing.md), so a
  // state can be reached with no key or click: `mode ide`, `rail <view key>`, `side on|off`, `below on|off`,
  // `tab <n>`, `screen <name>|none`, `open <view key>`, or any of the shell's commands.
  on("dev.run", (f) => {
    const [what, ...rest] = String(f?.line ?? "").trim().split(/\s+/);
    const arg = rest.join(" ");
    // Shown, not saved: a check never changes `[layout] mode`.
    if (what === "mode") setMode(arg === "ide" ? "ide" : "agent", false);
    else if (what === "rail") arg === "off" ? railOpen.set(false) : (railOpen.set(true), railTab.set(arg || "agents"));
    else if (what === "side") sideOpen.set(arg !== "off");
    // `panel <view key>`: the shown session's panel on that view (a second time closes it); `split`: split or unsplit.
    else if (what === "panel") current() && togglePanel(current()!, arg);
    else if (what === "split") toggleSplit();
    else if (what === "below") belowOpen.set(arg !== "off");
    else if (what === "tab") active.set(Math.max(0, Number(arg) - 1));
    else if (what === "screen") screen.set(arg === "none" || !arg ? null : (arg as Screen));
    else if (what === "open") wired.openView(arg);
    // `open-file <path>`: as a view's `run("open-file", [path])`: the Files extension opens it in the tab's Files pane.
    else if (what === "open-file") {
      const r = wired.runAsked("", "open-file", [arg], () => undefined);
      if (r && !r.ok) say(`✗ ${explain(r)}`);
    }
    else if (what === "queue") queueOpen.set(arg !== "off");
    // `web [address]`: a web page right of the focused pane (decision 0178), on that address when one is given; a path or
    // file:/// opens from the disk (0181). The Browser extension's command opens it, as its globe does (0184 §9).
    else if (what === "web") openWebPage(focusedPane(), arg.trim());
    // `quick-shell`: the rail caret's "Shell in ~"; `open-session <name>`: shows it, started when it is not running;
    // `close-session <name>`: stops it and removes it.
    else if (what === "quick-shell") act.quick?.();
    else if (what === "open-session") openSession(arg);
    else if (what === "close-session") void remove(arg);
    // `theme light|dark|system`: the shell's look; the host loads the views again with it.
    else if (what === "theme") setLook(arg);
    // `agent <launcher id>`: starts that launcher's agent in the workspace, as New agent's Start does;
    // `agent-in <launcher id> <folder>`: the same in another folder.
    else if (what === "agent" || what === "agent-in")
      call<Launcher[]>("launchers").then((all) => {
        const id = what === "agent" ? arg : rest[0];
        const folder = what === "agent" ? params.cwd : rest.slice(1).join(" ");
        const l = (all ?? []).find((x) => x.id === id && x.found);
        if (!l || !folder) return say(`✗ dev: no launcher ${id} found, or no folder`);
        screen.set(null);
        openAgent({ launcher: l, command: l.command, args: l.args, folder, machine: LOCAL, name: `${l.id} · dev`, size: terminalSize() }).then((i) => active.set(i));
      });
    // `restart-service`: Restart now (decision 0180), until the palette lists it.
    else if (what === "restart-service") restartNow();
    // A bare line is a command: the desktop's own (find, split, back…) first, as Commands runs them.
    else if (what && !runOwn(what)) runCommand(what);
  });

  // Where the host draws each view (its child window), in points.
  const sendBlocks = onChange((payload: unknown) => post("blocks", payload));
  effect(() => {
    // Under the boot screen no view's window shows: they come once it has faded.
    const frame = covered() || overlays() > 0 || screen() ? null : popupFrame();
    const pop = frame ? { key: frame.view.key, x: frame.x + 1, y: frame.y + 40, w: frame.w - 2, h: frame.h - 41 } : null;
    const foot = covered() || screen() || overlays() > 0 ? [] : footerBlocks();
    const payload = {
      blocks: covered() ? [] : [...viewBlocks().filter((b) => b.key !== pop?.key), ...sidebarBlocks(), ...foot, ...(pop ? [pop] : [])],
      // 6 more on the right and below a dialog that can be sized: its resize handles, where a press must not count as outside it.
      popup: frame ? { key: frame.view.key, x: frame.x, y: frame.y, w: frame.w + (frame.view.place === "popup" ? 0 : 6), h: frame.h + (frame.view.place === "popup" ? 0 : 6) } : null,
      footers: foot.map((b) => b.key),
      body: { y: TOP, h: body().h },
    };
    sendBlocks(payload);
  });

  /** A session drawn in one of the panes (the split shows two); a screen's backdrop dims it, never hides it. */
  const agentShown = (t: Tab) => panes().some((p) => p.id === t.id);
  // Whether each splitter is there, as a yes or no: read as the size itself, the size a drag changes would mount
  // the splitter anew on its first move and the drag would die there (it did).
  // A boolean: read as the frame itself, each new size would build the dialog again and end the drag sizing it.
  const popupShown = computed(() => !!(popup() && popupFrame() && !screen()));
  const gripRail = computed(() => railFull() && !screen());
  // The rail itself, full or icons: made again when it comes or goes, never as its width is dragged.
  const railShown = computed(() => railW() > 0);
  const gripBelow = computed(() => belowH() > 0 && !screen());
  // Drawn again when the theme changes (every part reads `ds` and `palette` as it draws), all but the terminals:
  // a terminal made again replays its output at a new size and the program's screen comes back torn.
  const Layout = () => (
    <>
      <TopBar run={runCommand} close={close} open={(key) => void wired.openView(key)} />
      <View style={{ flexDirection: "row", height: body().h }}>
        {railShown() ? <Rail run={runCommand} ask={wired.runAsked} /> : null}
        <View style={{ width: centre().w, flexDirection: "column" }}>
          {/* The session strip is drawn over the first rows of the body: the centre starts under it. */}
          <View style={{ height: centre().y - TOP }} />
          <View style={{ height: centre().h, flexDirection: "column" }}>{shownFolder() === null && liveTabs().every(inPlace) ? <Empty /> : shownFolder() !== null && !placeFront() && !shownDesk() ? <FolderEmpty /> : null}</View>
          {belowH() ? <BelowPane /> : null}
        </View>
      </View>
      {/* The folder in front: its tabs, right under the top bar. One an extension fills has none. */}
      {mode() === "ide" && shownFolder() !== null && !placeFront() ? (
        <View style={{ position: "absolute", left: centre().x, top: TOP }}>
          <Strip />
        </View>
      ) : null}
      <StatusBar run={runCommand} />
    </>
  );
  const Over = () => (
    <>
      {/* Orrery's own agent: the catalog's desktop drawing (`app/catalog/desktop.tsx`), in the centre under its header. */}
      <Each of={tabs().filter((t) => t.kind === "orrery")} key={(t: Tab) => t.id}>
        {(t: () => Tab) => (
          <View style={{ position: "absolute", left: agentShown(t()) ? bodyOf(t()).x : -8192, top: bodyOf(t()).y, width: bodyOf(t()).w, height: bodyOf(t()).h }}>
            <OrreryTab id={t().id} session="new" folder={t().cwd || undefined} onStatus={(s) => t().status.set(s)} visible={() => agentShown(t())} open={(key) => void wired.openView(key)} />
          </View>
        )}
      </Each>

      {/* The splitters, over their bands (sizes in points; released, the layout is saved as layout mode saves it). */}
      {gripRail() ? (
        <Splitter axis="x" style={() => ({ left: railW() - GRIP, top: TOP, width: GRIP, height: body().h })} start={railW} move={(w) => sizes.update((s) => ({ ...s, left: toSize.left(w) }))} end={saveLayout} />
      ) : null}
      {/* Each pane's panel: its splitter's band, left of the panel (its width lasts the run). */}
      <Each of={panes()} key={(t: Tab) => t.id}>
        {(t: () => Tab) => (
          <>
          {panelView(t()) && !screen() ? (
            <Splitter
              axis="x"
              invert
              style={() => {
                const r = innerOf(t());
                return { left: r.x + r.w - panelWidth(t()), top: r.y, width: GRIP, height: r.h };
              }}
              start={() => panelWidth(t())}
              move={(w) => panelW.set(Math.max(200, Math.round(w)))}
            />
          ) : null}
          </>
        )}
      </Each>
      {/* Between a group's panes: their shares of the tab, for the run. */}
      <Each of={screen() ? [] : splitters()} key={(g: { tab: string; i: number; axis: string }) => `${g.tab}:${g.i}:${g.axis}`}>
        {(g: () => { tab: string; i: number; axis: "x" | "y"; rect: { x: number; y: number; w: number; h: number } }) => (
          <Splitter
            axis={g().axis}
            style={() => ({ left: g().rect.x, top: g().rect.y, width: g().rect.w, height: g().rect.h })}
            start={() => paneSize(g().tab, g().i)}
            move={(v) => setPaneSize(g().tab, g().i, v)}
          />
        )}
      </Each>
      {gripBelow() ? (
        <Splitter axis="y" invert style={() => ({ left: centre().x, top: centre().y + centre().h, width: centre().w, height: GRIP })} start={belowH} move={(h) => sizes.update((s) => ({ ...s, below: toSize.below(h) }))} end={saveLayout} />
      ) : null}

      {updateOffered() && !screen() ? <UpdatePopup open={openChangelog} /> : null}
      {queueOpen() && !screen() ? <NeedsQueue /> : null}
      {screen() ? <Screens wired={{ ...wired, runCommand }} /> : null}
      {/* A question before something is removed or stopped: last, so it is over the bars and any screen. */}
      {question() ? <Confirm /> : null}
      {feedbackOpen() ? <Feedback /> : null}
      <SkillsFirstStart />{/* Orrery's skill, asked once on the first start (decision 0189 §6) */}
      {/* In a window the agent's terminal is a real control: hidden behind a screen it kept the keys. */}
      {/* Not for a screen that is its own search field (Commands, Go to): that field takes the keys itself, and
          this catcher, focusing after it, took them away (typing after a click on Commands went nowhere). */}
      {screen() && params.window && !["commands", "goto"].includes(screen()!) ? (
        <View
          focusable
          autoFocus
          ref={(r: any) => {
            for (const ms of [0, 50, 200]) setTimeout(() => r?.focus?.(), ms);
          }}
          style={{ position: "absolute", width: 1, height: 1, opacity: 0 }}
        />
      ) : null}
      {popupShown() ? <PopupFrame onClose={closePopup} /> : null}
    </>
  );
  return (
    <View style={{ width: W(), height: H(), ...(look(), windowText), backgroundColor: ds.bg }}>
      {look() >= 0 ? <Layout /> : null}
      {/* Each session's pane over the centre: its header and its panel; its terminal is drawn over it. Not in
          Layout: beside the rail's `{cond ? … : null}` it was built again, and drawn twice, as the rail folded. */}
      {look() >= 0 ? <Panes close={close} /> : null}
      {/* Always laid out at the terminal's box, shown or not (`app/terminal.tsx` says why). */}
      <Each of={tabs().filter((t) => t.kind === "agent")} key={(t: Tab) => t.id}>
        {(t: () => Tab) => (
          <AgentTerminal
            tab={t}
            box={() => termBox(t())}
            unit={[1, 1]}
            look={TERMINAL_LOOK}
            visible={() => agentShown(t())}
            // Of a split's two, the shown session's has the keys; typing in the other shows it.
            focused={() => agentKeys() && !webFocused() && current()?.id === t().id}
            // A press on a terminal whose program reads the mouse takes the keys back from a web pane beside it.
            onPressed={() => {
              const pane = webFocused() && paneIdOf(t());
              if (pane) focusPane(pane);
            }}
            onInput={(data) => {
              // The person is typing (`orrery.session.focus` leaves their tab): one assignment a key, nothing drawn.
              // A key only: a paste, or what the terminal answers a program, is no typing.
              if (isKey(data)) keyed();
              if (keptBehind(data)) return true;
              // A web pane focused beside it too: a press on a terminal gives it the field's focus, not its pane's.
              const pane = (current()?.id !== t().id || webFocused()) && paneIdOf(t());
              if (pane) focusPane(pane);
            }}
          />
        )}
      </Each>
      {look() >= 0 ? <Over /> : null}
      {/* Over the terminals: the open switcher and a drag's drop zones, then Comments, over a view's dialog too. */}
      <PaneLayers />
      <ThreadsHost />
    </View>
  );
}

/** The window: the boot screen until the node is reached, then the shell under it while it reads the sessions and
 *  attaches their terminals again, then the boot screen fades away over the shell (board `#boot`). A shell loaded
 *  again (`--dev`) finds the node there and goes through the shell's steps only. */
function Root() {
  const fade = signal(1);
  let fading = false;
  const since = Date.now();
  effect(() => {
    if (boot().phase !== "ready" || fading) return;
    fading = true;
    if (untracked(noBoot)) {
      covered.set(false);
      return;
    }
    // A cold start (the service had to be started) plays the Monogram once, however fast; a warm one hands over at once.
    setTimeout(() => tween(1, 0, HANDOVER_MS, (v) => fade.set(v), () => covered.set(false)), Math.max(0, bootMinMs() - (Date.now() - since)));
  });
  return (
    <View style={{ width: W(), height: H(), backgroundColor: ds.bg }}>
      {nodeReady() ? <App /> : null}
      {covered() ? (
        <View style={{ position: "absolute", left: 0, top: 0, width: W(), height: H(), opacity: fade() }}>
          {/* Before the shell there is no app to ask: a close quits. After, the newest buttons (the top bar's) close. */}
          <Boot caption={<WinButtons run={() => quit()} />} />
          {/* The top strip drags the window, as the top bar does; the caption buttons (3 by 36 points) stay pressable. */}
          <View desktop={{ windowDrag: true }} style={{ position: "absolute", left: 0, top: 0, width: W() - 108, height: TOP }} />
        </View>
      ) : null}
    </View>
  );
}

mount(Root);
