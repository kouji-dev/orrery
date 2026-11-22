// The shell (decisions 0141 §2, 0146): tabs of agent terminals, the views'
// blocks beside them, the panels over them. The host draws each view into
// the block posted here; the leader key reaches us as `leader` events.
import { cleanup, effect, mount, signal, Text, View } from "nsh";
import { Terminal } from "nsh/base";
import { call, explain, on, params, post, request, subscribe } from "./orrery.js";
import {
  CW,
  active,
  cols,
  current,
  extCommands,
  innerTab,
  leaderPending,
  rows,
  say,
  screen,
  tabs,
  viewFocus,
  views,
  viewsHidden,
  type Status,
  type Tab,
  type ViewInfo,
} from "./state.js";
import { Banner, BlockFrame, InnerTabs, KeyBar, TabHeader, TitleBar } from "./chrome.js";
import { banner, blocks, inner, narrow, terminalBox, viewArea } from "./geometry.js";
import { ListPanel, QuitPanel, StartPanel, StopPanel, addTab, closeTab, quit, trackFocus } from "./panels.js";
import { Extensions } from "./extensions.js";

/**
 * One agent's terminal: what the node kept, then what it prints (decision
 * 0145 §2); keys go back as `terminal.input`, the size as `terminal.resize`.
 */
function AgentTerminal(p: { tab: () => Tab; visible: () => boolean }) {
  const id = p.tab().id;
  let term: any;
  let early: string[] = [];
  const stopOut = subscribe("terminal.output", id, (f) => (term ? term.write(f.text) : early.push(f.text)));
  const stopExit = subscribe("terminal.exit", id, () => p.tab().status.set("done"));
  cleanup(() => {
    stopOut();
    stopExit();
  });
  request({ t: "terminal.attach", terminal: id }).catch((e) => say(`✗ ${p.tab().name}: ${explain(e)}`));
  effect(() => {
    if (p.visible() && !viewFocus()) term?.focus();
  });
  return (
    <Terminal
      ref={(r: any) => {
        term = r;
        for (const text of early) r.write(text);
        early = [];
        if (p.visible()) r.focus();
      }}
      onData={({ data }: { data: string }) => {
        post("input", { terminal: id, text: data });
        // A bell's "needs you" lasts until the next input (decision 0145 §5).
        if (p.tab().status() === "needs-you") p.tab().status.set("working");
      }}
      onResize={({ cols, rows }: { cols: number; rows: number }) => {
        request({ t: "terminal.resize", terminal: id, cols, rows }).catch(() => {});
      }}
      onBell={() => p.tab().status.set("needs-you")}
      accessibilityLabel={p.tab().name}
      style={{ flexGrow: 1, display: p.visible() ? "flex" : "none" }}
    />
  );
}

function App() {
  const closing = signal(0);
  const size = () => ({ cols: terminalBox().w, rows: terminalBox().h });

  // What the node holds: every terminal comes back as a tab (decision 0146, `back`).
  if (params.nodeError) {
    say(`✗ ${params.nodeError}`);
  } else {
    // The node answers `{ terminals: [...] }` (decision 0145 §1).
    request<{ terminals?: any[] }>({ t: "terminal.list" }).then(
      (answer) => {
        for (const t of answer?.terminals ?? []) addTab({ terminal: t.terminal, name: t.name, command: t.command, cwd: t.cwd, state: t.state });
        if (!tabs().length) screen.set("start");
        else {
          const waiting = tabs().findIndex((t) => t.status() === "needs-you");
          active.set(Math.max(0, waiting));
        }
      },
      (e) => {
        say(`✗ ${explain(e)}`);
        screen.set("start");
      },
    );
  }

  call<ViewInfo[]>("views").then((v) => views.set(v ?? []), () => {});
  on("views", (v) => views.set(v ?? []));
  on("view.focus", (f) => viewFocus.set(f?.key ?? null));
  on("node.lost", () => say("✗ The node went away: agents keep running there; start it with `orrery node up`, then reopen the app."));
  on("view.ask", (a) => {
    const ask = a?.ask ?? {};
    if (ask.op === "notify") say(`${a.ext}: ${ask.text}`);
    if (ask.op === "command") extCommands.update((l) => [...l.filter((c) => !(c.key === a.key && c.name === ask.name)), { key: a.key, ext: a.ext, name: ask.name }]);
    if (ask.op === "openTab") openView(`${a.ext}:${ask.surface}`);
    if (ask.op === "run") runCommand(String(ask.name ?? ""));
  });
  trackFocus();

  const openView = (key: string) => {
    const v = views().find((x) => x.key === key);
    if (!v) return say(`✗ No view ${key}: is its extension installed?`);
    const at = tabs().findIndex((t) => t.viewKey === key);
    if (at >= 0) return active.set(at);
    const tab: Tab = { id: `view:${key}`, kind: "view", name: v.title, command: "", cwd: params.cwd, machine: "this computer", viewKey: key, status: signal<Status>("idle") };
    tabs.update((l) => [...l, tab]);
    active.set(tabs().length - 1);
  };

  const runCommand = (what: string) => {
    screen.set(null);
    if (what.startsWith("ext:")) {
      const [, ext, surface, ...name] = what.split(":");
      return post("viewCommand", { key: `${ext}:${surface}`, name: name.join(":") });
    }
    switch (what) {
      case "new-agent":
        return screen.set("new-agent");
      case "close":
        closing.set(active());
        return closeTab(active(), true);
      case "extensions":
        return screen.set("extensions");
      case "machines":
        return say("Machines over SSH come next (plan 53 F1); this computer is the one connected.");
      case "views":
        return viewsHidden.update((h) => !h);
      case "commands":
      case "keys":
        return screen.set(what);
      case "quit":
        return quit(true);
    }
  };

  // The leader (decision 0146 §3): the host caught it, then one key.
  on("leader", (l) => {
    if (l?.key == null) return leaderPending.set(true);
    leaderPending.set(false);
    const k = String(l.key);
    if (k >= "1" && k <= "9") return tabs().length >= Number(k) && active.set(Number(k) - 1);
    if (k === "n") return active.update((i) => (tabs().length ? (i + 1) % tabs().length : 0));
    if (k === "p") return active.update((i) => (tabs().length ? (i + tabs().length - 1) % tabs().length : 0));
    if (k === "Escape") return;
    const map: Record<string, string> = { t: "new-agent", w: "close", e: "extensions", m: "machines", g: "views", ":": "commands", "?": "keys", q: "quit", l: "layout" };
    if (k === "l") return say("Layout mode comes next; write [layout] in config-ade.toml meanwhile.");
    if (map[k]) runCommand(map[k]);
  });

  // The blocks' insides, for the host to draw the views into.
  let posted = "";
  effect(() => {
    const list = screen() ? [] : blocks().flatMap((b) => {
      if (b.side === "inner" && innerTab() !== b.view.key) return [];
      const a = viewArea(b);
      return a && a.w > 0 && a.h > 0 ? [{ key: b.view.key, ...a }] : [];
    });
    const json = JSON.stringify(list);
    if (json !== posted) {
      posted = json;
      post("blocks", { blocks: list });
    }
  });
  // Under 100 columns a side view is an inner tab: back to the terminal when it goes.
  effect(() => {
    if (innerTab() !== "terminal" && !inner().some((v) => v.key === innerTab())) innerTab.set("terminal");
  });

  // What the side and bottom blocks take beside and under the terminal.
  const rightCols = () => cols() - terminalBox().x - terminalBox().w;
  const belowRows = () => blocks().filter((b) => b.side === "below").reduce((m, b) => Math.max(m, b.h), 0);
  const terminalShown = () => !screen() && current()?.kind === "agent" && (!narrow() || innerTab() === "terminal");
  return (
    // In a terminal a box is as tall as its content unless it fills
    // (nsh's terminal layout): the root and the body grow; sizes in cells
    // that must hold are spacers of text.
    <View style={{ flexGrow: 1, width: cols() * CW }}>
      <TitleBar onNew={() => screen.set("new-agent")} onExtensions={() => screen.set("extensions")} onMachines={() => runCommand("machines")} />
      <TabHeader />
      <View style={{ flexGrow: 1 }}>
        {screen() === "start" || screen() === "new-agent" ? (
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
        ) : screen() === "commands" || screen() === "keys" ? (
          <ListPanel kind={screen() as "commands" | "keys"} run={runCommand} />
        ) : null}
        <View style={{ flexGrow: 1, flexDirection: "column", display: screen() ? "none" : "flex" }}>
          {inner().length ? <InnerTabs /> : null}
          <View style={{ flexDirection: "row", flexGrow: 1 }}>
            {terminalBox().x ? <Text>{" ".repeat(terminalBox().x)}</Text> : null}
            <View style={{ flexGrow: 1 }}>
              <Each of={tabs().filter((t) => t.kind === "agent")} key={(t: Tab) => t.id}>
                {(t: () => Tab) => <AgentTerminal tab={t} visible={() => terminalShown() && current() === t()} />}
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
      {banner() ? <Banner /> : null}
      <KeyBar />
    </View>
  );
}

mount(App);
