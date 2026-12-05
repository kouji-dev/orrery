// The desktop shell (decision 0163, plan 58): the boards' window (`design/ade/ade.dc.html`) over the app's own
// logic. It draws; `app/wiring.js` does everything else, as for the terminal's shell.
import { computed, effect, mount, untracked, View } from "nsh";
import { ds, look, setLook, windowText } from "@getorrery/app/ui";
import { call, on, params, post } from "app/orrery.js";
import { LOCAL, active, current, say, popup, screen, sizes, tabs, views, type Screen, type Tab } from "app/state.js";
import { done as saveLayout } from "app/layout.js";
import { closeTab, openAgent, type Launcher } from "app/panels.js";
import { AgentTerminal } from "app/terminal.js";
import { wire } from "app/wiring.js";
import { OrreryTab } from "app/catalog/index.js";
import { GRIP, H, INSET, TOP, W, mode, agentsH, belowOpen, body, centre, queueOpen, footerBlocks, footerH, headH, leftView, overlays, popupFrame, railOpen, railSplit, railTab, railW, rightW, belowH, setMode, shellFocus, sideOpen, terminalBox, terminalSize, toSize, viewBlocks } from "./shell.js";
import { Confirm, Splitter, question } from "./bits.js";
import { TopBar } from "./topbar.js";
import { Rail } from "./rail.js";
import { CentreHead, Empty } from "./session.js";
import { BelowPane, Note, PopupFrame, SidePane } from "./panes.js";
import { StatusBar } from "./statusbar.js";
import { NeedsQueue, watchQueue } from "./needs.js";
import { watchUpdates } from "./update.js";
import { watchKeys } from "./keybind.js";
import { Screens, watchScreens } from "./screens.js";
import { DockTerminals, ShellDialogs, ShellSplitter, agentKeys, terminalDev, watchShells } from "./terminals.js";

/** The agents' terminals: 13-point mono, 18 points a row. */
const TERMINAL_LOOK = { fontFamily: ds.mono, fontSize: 13, lineHeight: 18 };
function App() {
  const wired = wire(terminalSize);
  const { closing, runCommand, closePopup } = wired;
  watchQueue();
  watchScreens();
  watchUpdates();
  watchShells();
  watchKeys(runCommand);
  const close = (i: number) => {
    screen.set(null);
    closing.set(i);
    closeTab(i, true);
  };

  // `--dev` only: a line written to the dev window's command file (docs: harness/docs/manual-testing.md), so a
  // state can be reached with no key or click: `mode ide`, `rail <view key>`, `side on|off`, `below on|off`,
  // `tab <n>`, `screen <name>|none`, `open <view key>`, or any of the shell's commands.
  on("dev.run", (f) => {
    const [what, ...rest] = String(f?.line ?? "").trim().split(/\s+/);
    const arg = rest.join(" ");
    if (what === "mode") setMode(arg === "ide" ? "ide" : "agent");
    else if (what === "rail") arg === "off" ? railOpen.set(false) : (railOpen.set(true), railTab.set(arg || "agents"));
    else if (what === "side") sideOpen.set(arg !== "off");
    else if (what === "below") belowOpen.set(arg !== "off");
    else if (what === "tab") active.set(Math.max(0, Number(arg) - 1));
    else if (what === "screen") screen.set(arg === "none" || !arg ? null : (arg as Screen));
    else if (what === "open") wired.openView(arg);
    // `open-file <path>`: as a view's `run("open-file", [path])`: the Files extension opens it in its File tab.
    else if (what === "open-file") {
      const r = wired.runAsked("", "open-file", [arg], () => undefined);
      if (r && !r.ok) say(`✗ ${r.refused ? `${r.refused.why}: ${r.refused.fix}` : r.error}`);
    }
    else if (what === "queue") queueOpen.set(arg !== "off");
    // `theme light|dark|system`: the shell's look; the host loads the views again with it.
    else if (what === "theme") setLook(arg);
    // `terminal on|off|new|split|close`: the bottom dock's plain terminals.
    else if (what === "terminal") terminalDev(arg);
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
    else if (what) runCommand(what);
  });

  // Where the host draws each view (its child window), in points.
  let posted = "";
  effect(() => {
    const frame = overlays() > 0 || screen() ? null : popupFrame();
    const pop = frame ? { key: frame.view.key, x: frame.x + 1, y: frame.y + 40, w: frame.w - 2, h: frame.h - 41 } : null;
    const foot = screen() || overlays() > 0 ? [] : footerBlocks();
    const payload = {
      blocks: [...viewBlocks().filter((b) => b.key !== pop?.key), ...foot, ...(pop ? [pop] : [])],
      popup: frame ? { key: frame.view.key, x: frame.x, y: frame.y, w: frame.w, h: frame.h } : null,
      footers: foot.map((b) => b.key),
      body: { y: TOP, h: body().h },
    };
    const json = JSON.stringify(payload);
    if (json !== posted) {
      posted = json;
      post("blocks", payload);
    }
  });

  const agentShown = (t: Tab) => !screen() && current() === t;
  // Whether each splitter is there, as a yes or no: read as the size itself, the size a drag changes would mount
  // the splitter anew on its first move and the drag would die there (it did).
  const gripRail = computed(() => railW() > 0 && !screen());
  const gripRight = computed(() => rightW() > 0 && !screen());
  const gripBelow = computed(() => belowH() > 0 && !screen());
  const gripSplit = computed(() => railW() > 0 && !!leftView() && !screen());
  /** IDE mode's centre is a card inset from its column (the board's); Agent mode's fills it. */
  const pad = () => (mode() === "ide" ? INSET : 0);
  // Drawn again when the theme changes (every part reads `ds` and `palette` as it draws), all but the terminals:
  // a terminal made again replays its output at a new size and the program's screen comes back torn.
  const Layout = () => (
    <>
      <TopBar run={runCommand} close={close} open={(key) => void wired.openView(key)} />
      <View style={{ flexDirection: "row", height: body().h }}>
        {railW() ? <Rail run={runCommand} ask={wired.runAsked} /> : null}
        <View style={{ width: centre().w, flexDirection: "column" }}>
          <View style={{ height: centre().h, flexDirection: "column" }}>
            <CentreHead run={runCommand} close={close} />
            {tabs().length === 0 ? <Empty run={runCommand} /> : null}
            {/* A view's tab that cannot draw says why, where its block would be. */}
            {current()?.kind === "view" ? <Note view={() => views().find((v) => v.key === current()?.viewKey)} /> : null}
          </View>
          {belowH() ? <BelowPane run={runCommand} /> : null}
        </View>
        {rightW() ? <SidePane /> : null}
      </View>
      {/* The footer views' rows (decision 0160 §6): the host draws each view there. */}
      {footerH() ? <View style={{ height: footerH(), borderTopWidth: 1, borderColor: ds.hair }} /> : null}
      <StatusBar run={runCommand} />
    </>
  );
  const Over = () => (
    <>
      {/* Orrery's own agent: the catalog's desktop drawing (`app/catalog/desktop.tsx`), in the centre under its header. */}
      <Each of={tabs().filter((t) => t.kind === "orrery")} key={(t: Tab) => t.id}>
        {(t: () => Tab) => (
          <View style={{ position: "absolute", left: agentShown(t()) ? centre().x + pad() : -8192, top: centre().y + headH(), width: centre().w - 2 * pad(), height: centre().h - headH() - pad() }}>
            <OrreryTab id={t().id} session="new" visible={() => agentShown(t())} open={(key) => void wired.openView(key)} />
          </View>
        )}
      </Each>

      {/* The splitters, over their bands (sizes in points; released, the layout is saved as layout mode saves it). */}
      {gripRail() ? (
        <Splitter axis="x" style={() => ({ left: railW() - GRIP, top: TOP, width: GRIP, height: body().h })} start={railW} move={(w) => sizes.update((s) => ({ ...s, left: toSize.left(w) }))} end={saveLayout} />
      ) : null}
      {gripRight() ? (
        <Splitter axis="x" invert style={() => ({ left: W() - rightW(), top: TOP, width: GRIP, height: body().h })} start={rightW} move={(w) => sizes.update((s) => ({ ...s, right: toSize.right(w) }))} end={saveLayout} />
      ) : null}
      {gripBelow() ? (
        <Splitter axis="y" invert style={() => ({ left: centre().x, top: centre().y + centre().h, width: centre().w, height: GRIP })} start={belowH} move={(h) => sizes.update((s) => ({ ...s, below: toSize.below(h) }))} end={saveLayout} />
      ) : null}
      {gripSplit() ? (
        <Splitter axis="y" style={() => ({ left: 0, top: TOP + agentsH(), width: railW() - GRIP, height: GRIP })} start={agentsH} move={(h) => railSplit.set(Math.max(0.15, Math.min(0.85, h / body().h)))} />
      ) : null}

      {belowH() && !screen() ? <ShellSplitter /> : null}

      {queueOpen() && !screen() ? <NeedsQueue /> : null}
      {screen() ? <Screens wired={wired} /> : null}
      {/* A question before something is removed or stopped: last, so it is over the bars and any screen. */}
      {question() ? <Confirm /> : null}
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
      {popup() && popupFrame() && !screen() ? <PopupFrame onClose={closePopup} /> : null}
      <ShellDialogs />
    </>
  );
  return (
    <View style={{ width: W(), height: H(), ...(look(), windowText), backgroundColor: ds.bg }}>
      {look() >= 0 ? <Layout /> : null}
      {/* Always laid out at the terminal's box, shown or not (`app/terminal.tsx` says why). */}
      <Each of={tabs().filter((t) => t.kind === "agent")} key={(t: Tab) => t.id}>
        {(t: () => Tab) => <AgentTerminal tab={t} box={terminalBox} unit={[1, 1]} look={TERMINAL_LOOK} visible={() => agentShown(t())} focused={agentKeys} onInput={() => void shellFocus.set(null)} />}
      </Each>
      <DockTerminals />
      {look() >= 0 ? <Over /> : null}
    </View>
  );
}

mount(App);
