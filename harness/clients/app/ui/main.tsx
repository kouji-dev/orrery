// The shell (decisions 0141 §2, 0146): tabs of agent terminals, the views'
// blocks beside them, the panels over them. The host draws each view into
// the block posted here; the leader key reaches us as `leader` events.
import { cleanup, effect, mount, signal, Text, View } from "nsh";
import { Terminal } from "nsh/base";
import { ask, call, explain, on, params, post, request, subscribe, typeTo } from "./orrery.js";
import {
  CW,
  LOCAL,
  active,
  cols,
  current,
  extCommands,
  fromNode,
  hostViews,
  jsonViews,
  refocus,
  innerTab,
  layoutMode,
  newFolder,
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
import { ListPanel, QuitPanel, SendPanel, StartPanel, StopPanel, addTab, askToSend, closeTab, quit, trackFocus } from "./panels.js";
import { Extensions } from "./extensions.js";
import { OrreryTab } from "./catalog/index.js";
import { AddMachine, Machines, trackMachines } from "./machines.js";
import { LayoutBar, LayoutKeys, Outline, enterLayout, showView, syncHidden } from "./layout.js";

/**
 * One agent's terminal: what the node kept, then what it prints (decision
 * 0145 §2); keys go back as `terminal.input`, the size as `terminal.resize`.
 */
function AgentTerminal(p: { tab: () => Tab; visible: () => boolean }) {
  const tab = p.tab();
  const id = tab.id;
  let term: any;
  let early: string[] = [];
  const stopOut = subscribe("terminal.output", id, (f) => (term ? term.write(f.text) : early.push(f.text)));
  const stopExit = subscribe("terminal.exit", id, () => tab.status.set("exited"));
  // What the CLI is doing (decision 0151), sent on a change and after every replay.
  const report = (s: unknown) => {
    const now = fromNode(s);
    if (now !== "needs-you") tab.last = now;
    if (tab.status() !== "exited") tab.status.set(now);
  };
  const stopState = subscribe("terminal.state", id, (f) => report(f.state));
  cleanup(() => {
    stopOut();
    stopExit();
    stopState();
  });
  // Attached again when its machine is back: the replay is the whole kept
  // output, so the screen is reset first (decision 0145 §2).
  effect(() => {
    if (tab.gen() > 0) {
      if (term) term.write("\x1bc");
      else early = [];
    }
    ask<{ state?: string }>(tab.machine, { t: "terminal.attach", terminal: tab.terminal }).then(
      (r) => r?.state && report(r.state),
      (e) => say(`✗ ${tab.name}: ${explain(e)}`),
    );
  });
  effect(() => {
    refocus();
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
        typeTo(tab.machine, tab.terminal, data);
        // "needs you" lasts until the next input, then the last reported state shows (decision 0151 §7).
        if (tab.status() === "needs-you") tab.status.set(tab.last ?? "running");
      }}
      onResize={({ cols, rows }: { cols: number; rows: number }) => {
        ask(tab.machine, { t: "terminal.resize", terminal: tab.terminal, cols, rows }).catch(() => {});
      }}
      onBell={() => p.tab().status.set("needs-you")}
      accessibilityLabel={p.tab().name}
      style={{ flexGrow: 1, display: p.visible() ? "flex" : "none" }}
    />
  );
}

type Answer = { ok: true; value?: unknown } | { ok: false; refused?: { why: string; fix: string }; error?: string };
/** The shell's commands a view may `run` (decision 0143). */
const COMMANDS = ["new-agent", "close", "extensions", "machines", "layout", "views", "commands", "keys", "quit"];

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

  // The host's views and its JSON surfaces (decision 0155) lay out as one list.
  const lay = () => {
    views.set([...hostViews(), ...jsonViews()]);
    syncHidden(views());
  };
  const gotSurfaces = (l: ViewInfo[] | null) => {
    jsonViews.set(l ?? []);
    lay();
  };
  const gotViews = (v: ViewInfo[] | null) => {
    hostViews.set(v ?? []);
    lay();
    // An install changes the list: the host reads the JSON surfaces again (running ones keep running).
    call<ViewInfo[]>("surfaces").then(gotSurfaces, () => {});
  };
  call<ViewInfo[]>("views").then(gotViews, () => {});
  on("views", gotViews);
  on("surfaces", gotSurfaces);
  // A JSON surface's `prompt.stage`: an Orrery tab fills its input; anywhere else it is said.
  on("surface.stage", (f) => {
    if (current()?.kind !== "orrery") say(`${f?.ext}: ${f?.text}  (open an Orrery tab to send it)`);
  });
  // Its `prompt.send` from a press: typed into the agent only after yes (decision 0153).
  on("surface.send", (f) => {
    const t = current();
    const text = String(f?.text ?? "");
    if (t?.kind !== "agent" || t.status() === "exited") return say(`✗ ${f?.ext} wants to send a prompt: open an agent tab first`);
    askToSend({ ext: String(f?.ext ?? "An extension"), agent: t.name, text, go: () => typeTo(t.machine, t.terminal, `\x1b[200~${text}\x1b[201~\r`), no: () => {} });
  });
  on("view.focus", (f) => viewFocus.set(f?.key ?? null));
  trackMachines(on);
  on("node.lost", () => say("✗ The node went away: agents keep running there; start it with `orrery node up`, then reopen the app."));
  on("view.ask", (a) => {
    const ask = a?.ask ?? {};
    if (ask.op === "notify") say(`${a.ext}: ${ask.text}`);
    if (ask.op === "command") extCommands.update((l) => [...l.filter((c) => !(c.key === a.key && c.name === ask.name)), { key: a.key, ext: a.ext, name: ask.name }]);
    if (ask.op === "openTab") answer(a, openView(`${a.ext}:${ask.surface}`, ask.props));
    if (ask.op === "run") {
      const r = runAsked(String(a.ext ?? ""), String(ask.name ?? ""), Array.isArray(ask.args) ? ask.args.map(String) : [], (later) => answer(a, later));
      if (r) answer(a, r);
    }
  });
  trackFocus();

  /** A view's `run` / `openTab` gets what happened, as a Result (host `orrery.answer`). */
  const answer = (a: any, r: Answer) => {
    if (a?.id) call("answer", { id: a.id, ...r }).catch(() => {});
  };

  const openView = (key: string, props?: unknown): Answer => {
    const v = views().find((x) => x.key === key);
    if (!v) {
      say(`✗ No view ${key}: is its extension installed?`);
      return { ok: false, error: `no view ${key}: declare it as [surface] in its orrery.toml, or install its extension` };
    }
    if (props && typeof props === "object" && Object.keys(props).length) post("viewProps", { key, props });
    const at = tabs().findIndex((t) => t.viewKey === key);
    if (at >= 0) {
      active.set(at);
      return { ok: true, value: { tab: tabs()[at].id } };
    }
    const tab: Tab = { id: `view:${key}`, terminal: "", kind: "view", name: v.title, command: "", cwd: params.cwd, machine: LOCAL, viewKey: key, status: signal<Status>("idle"), gen: signal(0) };
    tabs.update((l) => [...l, tab]);
    active.set(tabs().length - 1);
    return { ok: true, value: { tab: tab.id } };
  };

  /**
   * A view's `run(name, args)`: the shell's commands, `agent.send` and
   * `agent.new`. `null` means the answer comes later, through `later`.
   */
  const runAsked = (ext: string, name: string, args: string[], later: (r: Answer) => void): Answer | null => {
    if (name === "agent.send") {
      const [agent, ...rest] = args;
      const t = tabs().find((x) => x.kind === "agent" && x.id === agent);
      if (!t)
        return { ok: false, refused: { why: `no agent ${agent ?? "(none given)"} is open`, fix: "pass an id from agents(): it lists the agents open now" } };
      if (t.status() === "exited")
        return { ok: false, refused: { why: `${t.name} has exited`, fix: "start it again with New agent, then send to the new one" } };
      const text = rest.join(" ");
      askToSend({
        ext: ext || "An extension",
        agent: t.name,
        text,
        // One bracketed paste, then Enter, in one input so nothing comes between.
        go: () => {
          typeTo(t.machine, t.terminal, `\x1b[200~${text}\x1b[201~\r`);
          later({ ok: true, value: { agent: t.id } });
        },
        no: () => later({ ok: false, refused: { why: "the person declined to send it", fix: "nothing to fix: ask again when they want it sent" } }),
      });
      return null;
    }
    if (name === "agent.new") {
      newFolder.set(args.join(" ").trim() || null);
      runCommand("new-agent");
      return { ok: true, value: null };
    }
    if (COMMANDS.includes(name) || name.startsWith("ext:")) {
      runCommand(name);
      return { ok: true, value: null };
    }
    return { ok: false, error: `\`${name}\` is not a command: ${COMMANDS.join(", ")}, agent.send <agent> <text> or agent.new <folder>` };
  };

  const runCommand = (what: string) => {
    screen.set(null);
    if (what.startsWith("show:")) return showView(what.slice(5));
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
        return screen.set("machines");
      case "layout": {
        const why = enterLayout();
        return why ? say(why) : undefined;
      }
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
    if (map[k]) runCommand(map[k]);
  });

  // The blocks' insides, for the host to draw the views into.
  let posted = "";
  effect(() => {
    // In layout mode the shell outlines the blocks and keeps the keys.
    const list = screen() || layoutMode() ? [] : blocks().flatMap((b) => {
      // The shell draws a JSON surface itself: the host draws nothing there, and it takes no keys.
      if (b.view.kind === "json") return [];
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
  const terminalShown = () => !screen() && !layoutMode() && current()?.kind === "agent" && (!narrow() || innerTab() === "terminal");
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
              <Each of={tabs().filter((t) => t.kind === "agent")} key={(t: Tab) => t.id}>
                {(t: () => Tab) => <AgentTerminal tab={t} visible={() => terminalShown() && current() === t()} />}
              </Each>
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
      <KeyBar />
    </View>
  );
}

mount(App);
