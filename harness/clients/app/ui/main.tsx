// The shell (decisions 0141 §2, 0146): tabs of agent terminals, the views'
// blocks beside them, the panels over them. The host draws each view into
// the block posted here; the leader key reaches us as `leader` events.
import { effect, mount, signal, Text, untracked, View } from "nsh";
import { windowText, clamp } from "./sdk/ui.js";
import { ask, call, explain, on, params, post, refusal, request, subscribe, typeTo } from "./orrery.js";
import {
  C,
  CH,
  CW,
  LOCAL,
  active,
  base,
  clip,
  cols,
  current,
  extCommands,
  fromNode,
  hiddenViews,
  hostViews,
  jsonViews,
  refocus,
  innerTab,
  layoutMode,
  newFolder,
  newSaved,
  leaderPending,
  popup,
  rows,
  say,
  screen,
  tabs,
  viewFocus,
  views,
  viewsHidden,
  type Status,
  type SavedAgent,
  type Tab,
  type ViewInfo,
} from "./state.js";
import { Banner, BlockFrame, InnerTabs, KeyBar, PopupFrame, TabHeader, TitleBar } from "./chrome.js";
import { banner, blocks, bodyHeight, bodyTop, footerBlocks, footers, inner, narrow, popupBlock, terminalBox, viewArea, type Block } from "./geometry.js";
import { ListPanel, QuitPanel, RenamePanel, SendPanel, StartPanel, StopPanel, addTab, askToSend, closeTab, openAgent, quit, trackFocus, type Launcher } from "./panels.js";
import { Extensions } from "./extensions.js";
import { MigratePanel, checkMigration } from "./migrate.js";
import { OrreryTab } from "./catalog/index.js";
import { AddMachine, Machines, trackMachines } from "./machines.js";
import { LayoutBar, LayoutKeys, Outline } from "./layout.js";
import { AgentTerminal, modesRev } from "./terminal.js";
import { wire } from "./wiring.js";

/** What a footer's row says while its view is not running (it has no frame to say it): why, and the fix. */
function footerNote(v: ViewInfo): string {
  if (v.state !== "stopped" && v.state !== "refused" && v.state !== "consent") return " ";
  const why = v.state === "consent" ? "asks for more than you allowed" : String(v.detail?.why ?? v.detail ?? v.state);
  const fix = v.state === "consent" ? "open Extensions (ctrl+space e) to allow it" : String(v.detail?.fix ?? "press this line to reload it");
  return clip(` ✗ ${v.title}: ${why}. ${fix}`, cols() - 1);
}

function App() {
  const size = () => ({ cols: terminalBox().w, rows: terminalBox().h });
  // Everything that is not drawing (`wiring.ts`).
  const { closing, runCommand, closePopup } = wire(size);

  // The blocks' insides, for the host to draw the views into.
  let posted = "";
  effect(() => {
    const area = (b: Block) => {
      const a = viewArea(b);
      return a && a.w > 0 && a.h > 0 ? [{ key: b.view.key, ...a }] : [];
    };
    // In layout mode the shell outlines the blocks and keeps the keys.
    const panes = screen() || layoutMode() ? [] : blocks().flatMap((b) => {
      // The shell draws a JSON surface itself: the host draws nothing there, and it takes no keys.
      if (b.view.kind === "json") return [];
      if (b.side === "inner" && innerTab() !== b.view.key) return [];
      return area(b);
    });
    // The footer rows stay under every screen; the popup is drawn last, over the dimmed body.
    const foot = footerBlocks().filter((b) => b.view.kind !== "json").flatMap(area);
    const pop = popupBlock();
    const list = [...panes, ...foot, ...(pop ? area(pop) : [])];
    const payload = {
      blocks: list,
      popup: pop ? { key: pop.view.key, x: pop.x, y: pop.y, w: pop.w, h: pop.h } : null,
      footers: foot.map((b) => b.key),
      body: { y: bodyTop, h: bodyHeight() },
    };
    const json = JSON.stringify(payload);
    if (json !== posted) {
      posted = json;
      post("blocks", payload);
    }
  });
  // Under 100 columns a side view is an inner tab: back to the terminal when it goes.
  effect(() => {
    if (innerTab() !== "terminal" && !inner().some((v) => v.key === innerTab())) innerTab.set("terminal");
  });

  // What the side and bottom blocks take beside and under the terminal.
  const rightCols = () => cols() - terminalBox().x - terminalBox().w;
  const belowRows = () => blocks().filter((b) => b.side === "below").reduce((m, b) => Math.max(m, b.h), 0);
  const terminalShown = () => !screen() && !layoutMode() && current()?.kind === "agent" && (!narrow() || innerTab() === "terminal");
  // nsh 0.6.1's Terminal takes no typing in a terminal: there the host sends the
  // keys itself while the agent has them, as `typed` (above). A window types natively.
  // With it, where the agent's terminal is and whether its program reads the mouse: a click
  // there is the agent's (sent to it when it reads the mouse), never the shell's.
  const boxNow = () => {
    const box = terminalBox();
    return { x: box.x, y: bodyTop + (inner().length ? 2 : 0), w: box.w, h: box.h };
  };
  // The agents' box as it was when an agent's tab was last shown: a view's own tab, a panel or layout mode
  // changes what is around, not the size the agents' programs have.
  const agentBox = signal(untracked(boxNow));
  effect(() => {
    if (!terminalShown()) return;
    const now = boxNow();
    const was = untracked(agentBox);
    if (now.x !== was.x || now.y !== was.y || now.w !== was.w || now.h !== was.h) agentBox.set(now);
  });
  effect(() => {
    modesRev();
    const t = current();
    const at = terminalShown() ? boxNow() : null;
    post("keysToAgent", { on: terminalShown() && !viewFocus(), box: at, mouse: t?.mouse === true, sgr: t?.sgr === true, motion: t?.motion ?? 0 });
  });
  return (
    // In a terminal a box is as tall as its content unless it fills
    // (nsh's terminal layout): the root and the body grow; sizes in cells
    // that must hold are spacers of text.
    <View style={{ flexGrow: 1, width: cols() * CW, ...windowText }}>
      <TitleBar
        onNew={() => screen.set("new-agent")}
        onExtensions={() => screen.set("extensions")}
        onMachines={() => runCommand("machines")}
        onClose={(i) => {
          // A working agent asks first (the Stop panel closes tab `i`); a view's tab closes at once.
          screen.set(null);
          closing.set(i);
          closeTab(i, true);
        }}
      />
      {/* Extensions and Machines draw their own header in its place (design: extensions, machines). */}
      {screen() === "extensions" || screen() === "machines" || screen() === "machine-add" ? null : <TabHeader />}
      <View style={{ flexGrow: 1 }}>
        {screen() === "migrate" ? (
          <MigratePanel />
        ) : screen() === "start" || screen() === "new-agent" ? (
          <StartPanel
            first={screen() === "start"}
            size={size}
            opened={(i) => {
              active.set(i);
              screen.set(null);
            }}
          />
        ) : screen() === "extensions" ? (
          <Extensions />
        ) : screen() === "close" ? (
          <StopPanel index={closing} />
        ) : screen() === "quit" ? (
          <QuitPanel />
        ) : screen() === "rename" ? (
          <RenamePanel />
        ) : screen() === "send" ? (
          <SendPanel />
        ) : screen() === "machines" ? (
          <Machines />
        ) : screen() === "machine-add" ? (
          <AddMachine />
        ) : screen() === "commands" || screen() === "keys" ? (
          <ListPanel kind={screen() as "commands" | "keys"} run={runCommand} />
        ) : null}
        <View style={{ flexGrow: 1, flexDirection: "column", display: screen() ? "none" : "flex" }}>
          {inner().length ? <InnerTabs /> : null}
          <View style={{ flexDirection: "row", flexGrow: 1 }}>
            {terminalBox().x ? <Text>{" ".repeat(terminalBox().x)}</Text> : null}
            <View style={{ flexGrow: 1 }}>
              {layoutMode() && current()?.kind === "agent" ? <Outline w={terminalBox().w} h={terminalBox().h} /> : null}
              {/* The room the agent's terminal is drawn in (it is placed over it, below). */}
              {current()?.kind === "agent" && !layoutMode() ? <Text>{Array(terminalBox().h).fill(" ").join("\n")}</Text> : null}
              <Each of={tabs().filter((t) => t.kind === "orrery")} key={(t: Tab) => t.id}>
                {(t: () => Tab) => <OrreryTab id={t().id} session="new" visible={() => !screen() && current() === t()} />}
              </Each>
            </View>
            {rightCols() ? <Text>{" ".repeat(rightCols())}</Text> : null}
          </View>
          {belowRows() ? <Text>{Array(belowRows()).fill(" ").join("\n")}</Text> : null}
          <Each of={blocks()}>{(b: () => any) => <BlockFrame block={b} />}</Each>
          {tabs().length === 0 && !screen() ? (
            <Text onPress={() => screen.set("start")}> No agent yet: ctrl+space t starts one.</Text>
          ) : null}
        </View>
      </View>
      {layoutMode() ? <LayoutKeys /> : null}
      {layoutMode() ? <LayoutBar /> : banner() ? <Banner /> : null}
      {/* The footer views' rows (decision 0160 §6): the host draws each view there, full width. */}
      {/* A footer view that is not running has no frame to say so: its row does, and a press reloads it. */}
      {footers().map((v) => (
        <Text style={{ ...clamp(1), color: C.er }} onPress={() => post("reload", { key: v.key })}>
          {footerNote(v)}
        </Text>
      ))}
      <KeyBar />
      <Each of={tabs().filter((t) => t.kind === "agent")} key={(t: Tab) => t.id}>
        {(t: () => Tab) => <AgentTerminal tab={t} box={agentBox} visible={() => terminalShown() && current() === t()} />}
      </Each>
      {/* In a window the agent's terminal is a real control: hidden behind a screen it kept the keys, and a screen
          with no field of its own (Extensions, Machines, Quit) heard none. This takes them while a screen is open. */}
      {params.window && screen() ? (
        <View
          focusable
          autoFocus
          ref={(r: any) => {
            for (const ms of [0, 50, 200]) setTimeout(() => r?.focus?.(), ms);
          }}
          style={{ position: "absolute", width: 1, height: 1, opacity: 0 }}
        />
      ) : null}
      {/* Last, so it is over the agent's terminal and the blocks. */}
      {popupBlock() ? <PopupFrame block={() => popupBlock()!} onClose={closePopup} /> : null}
    </View>
  );
}

mount(App);
