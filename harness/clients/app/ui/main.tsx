// The shell (decisions 0141 §2, 0146): tabs of agent terminals, the views'
// blocks beside them, the panels over them. The host draws each view into
// the block posted here; the leader key reaches us as `leader` events.
import { cleanup, effect, mount, signal, Text, untracked, View } from "nsh";
import { Terminal } from "nsh/base";
import { windowText } from "./sdk/ui.js";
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
import { ListPanel, QuitPanel, SendPanel, StartPanel, StopPanel, addTab, askToSend, closeTab, openAgent, quit, trackFocus, type Launcher } from "./panels.js";
import { Extensions } from "./extensions.js";
import { MigratePanel, checkMigration } from "./migrate.js";
import { OrreryTab } from "./catalog/index.js";
import { AddMachine, Machines, trackMachines } from "./machines.js";
import { LayoutBar, LayoutKeys, Outline, cyclePane, enterLayout, showView, syncHidden, toggleViews } from "./layout.js";

/** The modes a program sets in its output that change what its keys send: the last one said wins. */
function modes(tab: Tab, text: string) {
  const last = (on: string, off: string) => {
    const [a, b] = [text.lastIndexOf(on), text.lastIndexOf(off)];
    return a === b ? undefined : a > b;
  };
  tab.paste = last("\x1b[?2004h", "\x1b[?2004l") ?? tab.paste;
  tab.appCursor = last("\x1b[?1h", "\x1b[?1l") ?? tab.appCursor;
  // Mouse reports (any of xterm's three) and their SGR encoding: the host sends clicks only then.
  const was = [tab.mouse, tab.sgr, tab.motion];
  const levels = (tab.mouseModes ??= {});
  for (const m of ["1000", "1002", "1003"]) levels[m] = last(`\x1b[?${m}h`, `\x1b[?${m}l`) ?? levels[m];
  tab.mouse = !!(levels["1000"] || levels["1002"] || levels["1003"]);
  // The moves it reads: with a button held (`?1002`), or all of them (`?1003`).
  tab.motion = levels["1003"] ? 2 : levels["1002"] ? 1 : 0;
  tab.sgr = last("\x1b[?1006h", "\x1b[?1006l") ?? tab.sgr;
  if (was[0] !== tab.mouse || was[1] !== tab.sgr || was[2] !== tab.motion) modesRev.update((n) => n + 1);
}
const modesRev = signal(0);

/** `--ink-3` as a program's foreground: nsh draws a neutral grey as its secondary text. */
const MUTED_FG = "\x1b[38;2;138;139;140m";
export type FaintState = { on: boolean; fg: string; grey: boolean; carry: string };
/**
 * nsh 0.6.1's Terminal draws faint text (SGR 2: a placeholder, a hint) at full strength in a terminal. There
 * the faint text of a neutral colour gets the muted grey as its colour, and its own colour back when faint
 * ends. A window draws faint itself.
 *
 * shortcut: `38:2::r:g:b` (colons) is not read as a colour, and faint text in a colour stays as bright as
 * nsh draws it; upgrade when nsh draws SGR 2.
 */
export function faint(st: FaintState, text: string): string {
  if (text.includes("\x1bc")) Object.assign(st, { on: false, fg: "39", grey: false });
  text = st.carry + text;
  // An escape cut by the chunk's end waits for its rest.
  const cut = text.match(/\x1b(?:\[[0-9;:]*)?$/);
  st.carry = cut ? cut[0] : "";
  if (cut) text = text.slice(0, cut.index);
  return text.replace(/\x1b\[([0-9;]*)m/g, (seq: string, body: string) => {
    const ps = body === "" ? ["0"] : body.split(";");
    for (let i = 0; i < ps.length; i++) {
      const n = Number(ps[i] || 0);
      if (n === 0) Object.assign(st, { on: false, fg: "39" });
      else if (n === 2) st.on = true;
      else if (n === 22) st.on = false;
      else if (n === 39 || (n >= 30 && n <= 37) || (n >= 90 && n <= 97)) st.fg = String(n);
      else if (n === 38 || n === 48 || n === 58) {
        // `38;5;n` or `38;2;r;g;b`: the colour's own numbers are not codes.
        const take = ps[i + 1] === "5" ? 3 : ps[i + 1] === "2" ? 5 : 1;
        if (n === 38) st.fg = ps.slice(i, i + take).join(";");
        i += take - 1;
      }
    }
    const neutral = st.fg === "39" || st.fg === "37" || st.fg === "97";
    if (st.on && neutral) {
      st.grey = true;
      return seq + MUTED_FG;
    }
    if (!st.grey) return seq;
    st.grey = false;
    return `${seq}\x1b[${st.fg}m`;
  });
}

/** What the terminal client typed, as this tab's program reads it. */
function forProgram(tab: Pick<Tab, "paste" | "appCursor">, text: string, paste: boolean): string {
  if (paste) return tab.paste ? `\x1b[200~${text}\x1b[201~` : text;
  return tab.appCursor ? text.replace(/\x1b\[([ABCDHF])/g, "\x1bO$1") : text;
}

/**
 * One agent's terminal: what the node kept, then what it prints (decision
 * 0145 §2); keys go back as `terminal.input`, the size as `terminal.resize`.
 */
function AgentTerminal(p: { tab: () => Tab; visible: () => boolean; box: () => { x: number; y: number; w: number; h: number } }) {
  const tab = p.tab();
  const id = tab.id;
  let term: any;
  let early: string[] = [];
  // One write a frame, not one a chunk: each write redraws the rows shown, and nsh frees what a redraw replaced
  // only once the app is idle. A stream of small chunks (a build's log, a model's answer) held about a gigabyte
  // more each second it lasted, up to 10 GB, until it stopped.
  let held = "";
  let later: any = null;
  const flush = () => {
    later = null;
    const text = held;
    held = "";
    if (text) term?.write(text);
  };
  const write = (text: string) => {
    held += text;
    later ??= setTimeout(flush, 16);
  };
  const stopOut = subscribe("terminal.output", id, (f) => {
    modes(tab, String(f.text ?? ""));
    const text = params.window ? f.text : faint((tab.faint ??= { on: false, fg: "39", grey: false, carry: "" }), String(f.text ?? ""));
    term ? write(text) : early.push(text);
  });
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
      // What waits to be written is of the screen that is reset: dropped with it.
      held = "";
      if (term) term.write("\x1bc");
      else early = [];
    }
    ask<{ state?: string }>(tab.machine, { t: "terminal.attach", terminal: tab.terminal }).then(
      (r) => r?.state && report(r.state),
      (e) => say(`✗ ${tab.name}: ${explain(e)}`),
    );
  });
  // The keys come back to the agent whenever nothing else holds them: no view
  // focused, no screen (New agent, Extensions…) and not laying out.
  // nsh drops a focus request for what is not laid out yet (a terminal just
  // mounted, or shown again) or outside the open panel's scope, so it is asked
  // again after the next layouts.
  const wants = () => p.visible() && !viewFocus() && !screen() && !layoutMode();
  const focusSoon = () => {
    for (const ms of [0, 50, 200]) setTimeout(() => wants() && term?.focus(), ms);
  };
  effect(() => {
    refocus();
    if (wants()) focusSoon();
  });
  return (
    <Terminal
      ref={(r: any) => {
        term = r;
        for (const text of early) r.write(text);
        early = [];
        if (wants()) focusSoon();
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
      // A terminal's row is one cell (16 points); nsh's default of 18 left the last rows of the box unused and
      // the program's rows three lower than the box (a click landed on the wrong row). A window keeps nsh's.
      {...(params.window ? {} : { lineHeight: CH })}
      // Always laid out at the agent's box, shown or not: a hidden one sits out of sight at the same size.
      // Taken out of the layout instead (`display: none`), nsh shrank it to one row and the program was
      // resized on every change of tab and every panel opened: a full redraw each time for a CLI like
      // Claude Code, and a shell's screen pushed into its scrollback.
      style={{
        position: "absolute",
        left: (p.visible() ? p.box().x : -4096) * CW,
        top: p.box().y * CH,
        width: p.box().w * CW,
        height: p.box().h * CH,
        opacity: p.visible() ? 1 : 0,
      }}
    />
  );
}

type Answer = { ok: true; value?: unknown } | { ok: false; refused?: { why: string; fix: string }; error?: string };
/** The shell's commands a view may `run` (decision 0143). */
const COMMANDS = ["new-agent", "close", "extensions", "machines", "layout", "views", "commands", "keys", "quit"];

/** What a footer's row says while its view is not running (it has no frame to say it): why, and the fix. */
function footerNote(v: ViewInfo): string {
  if (v.state !== "stopped" && v.state !== "refused" && v.state !== "consent") return " ";
  const why = v.state === "consent" ? "asks for more than you allowed" : String(v.detail?.why ?? v.detail ?? v.state);
  const fix = v.state === "consent" ? "open Extensions (ctrl+space e) to allow it" : String(v.detail?.fix ?? "press this line to reload it");
  return clip(` ✗ ${v.title}: ${why}. ${fix}`, cols() - 1);
}

function App() {
  const closing = signal(0);
  const size = () => ({ cols: terminalBox().w, rows: terminalBox().h });

  // The old ADE's projects and agents: asked once, before anything else (decision 0159 §1).
  checkMigration();
  // The first run's Start waits behind that question.
  const startScreen = () => screen() !== "migrate" && screen.set("start");
  // What the node holds: every terminal comes back as a tab (decision 0146, `back`).
  if (params.nodeError) {
    say(`✗ ${params.nodeError}`);
  } else {
    // The node answers `{ terminals: [...] }` (decision 0145 §1).
    request<{ terminals?: any[] }>({ t: "terminal.list" }).then(
      (answer) => {
        for (const t of answer?.terminals ?? []) addTab({ terminal: t.terminal, name: t.name, command: t.command, cwd: t.cwd, state: t.state });
        if (!tabs().length) startScreen();
        else {
          const waiting = tabs().findIndex((t) => t.status() === "needs-you");
          active.set(Math.max(0, waiting));
        }
      },
      (e) => {
        say(`✗ ${explain(e)}`);
        startScreen();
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
  // A screen (New agent, Extensions…) takes the keys from a view, as Layout mode does: a view that opened one
  // (enter in Projects) kept them, and the screen heard neither esc nor the arrows until a click.
  effect(() => {
    if (screen() && untracked(viewFocus)) {
      viewFocus.set(null);
      post("viewFocus", { key: null });
    }
  });
  // `esc`, or a press outside the popup, in the terminal client.
  on("popup.close", () => closePopup());
  // What the person typed with the agent's tab shown, from the terminal client (see `keysToAgent`).
  on("typed", (f) => {
    const t = current();
    if (t?.kind !== "agent") return;
    typeTo(t.machine, t.terminal, forProgram(t, String(f?.text ?? ""), f?.paste === true));
    if (t.status() === "needs-you") t.status.set(t.last ?? "running");
  });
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
    if (v.place === "popup") return openPopup(v, props);
    if (props && typeof props === "object" && Object.keys(props).length) post("viewProps", { key, props });
    // `title` in its props names the tab (a file's name); else the view's own title.
    const given = (props as { title?: unknown } | undefined)?.title;
    const name = typeof given === "string" && given.trim() ? given.trim() : v.title;
    const at = tabs().findIndex((t) => t.viewKey === key);
    if (at >= 0) {
      if (tabs()[at].name !== name) tabs.update((l) => l.map((t, i) => (i === at ? { ...t, name } : t)));
      active.set(at);
      return { ok: true, value: { tab: tabs()[at].id } };
    }
    const tab: Tab = { id: `view:${key}`, terminal: "", kind: "view", name, command: "", cwd: params.cwd, machine: LOCAL, viewKey: key, status: signal<Status>("idle"), gen: signal(0) };
    tabs.update((l) => [...l, tab]);
    active.set(tabs().length - 1);
    return { ok: true, value: { tab: tab.id } };
  };

  /** What had the keys before the popup opened: they go back there when it closes. */
  let beforePopup: string | null = null;
  const openPopup = (v: ViewInfo, props?: unknown): Answer => {
    if (cols() < 40 || rows() < 8) {
      const why = `${v.title} needs 40 columns and 8 rows, and this terminal has ${cols()} by ${rows()}`;
      say(`✗ ${why}: make the terminal larger`);
      return { ok: false, refused: { why, fix: "make the terminal larger, then open it again" } };
    }
    // Always, even with no props: the view runs since the start, and this is how it hears that it opened.
    post("viewProps", { key: v.key, props: props && typeof props === "object" ? props : {} });
    // A second popup replaces the first; the keys still go back to what had them before both.
    if (!popup()) beforePopup = viewFocus();
    popup.set(v.key);
    viewFocus.set(v.key);
    post("viewFocus", { key: v.key });
    return { ok: true, value: { tab: `popup:${v.key}` } };
  };
  const closePopup = () => {
    if (!popup()) return;
    popup.set(null);
    const back = beforePopup && views().some((v) => v.key === beforePopup) ? beforePopup : null;
    beforePopup = null;
    viewFocus.set(back);
    post("viewFocus", { key: back });
  };
  // A screen or layout mode takes the whole body: the popup closes.
  effect(() => {
    if (screen() || layoutMode()) untracked(closePopup);
  });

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
    // New agent filled in with a saved agent (decision 0159 §6); Start stays the person's.
    const saved = name === "new-agent" ? args[0]?.match(/^saved:(.+)$/)?.[1] : undefined;
    if (saved !== undefined) {
      call<{ savedAgents?: SavedAgent[] }>("saved").then(
        (r) => {
          const agent = (r?.savedAgents ?? []).find((a) => a.name === saved);
          if (!agent)
            return later({ ok: false, refused: { why: `no saved agent ${saved}`, fix: "pass a name from savedAgents(): it lists the [[agents]] of config-ade.toml" } });
          newSaved.set(agent);
          runCommand("new-agent");
          later({ ok: true, value: null });
        },
        (e) => later({ ok: false, error: explain(e) }),
      );
      return null;
    }
    // `agent.open saved:<name> [new]` (decision 0162): a saved agent's tab, at once. It goes on with its session
    // when it has one and its launcher resumes; `new` starts a new session in the same folder.
    if (name === "agent.open") {
      const wanted = args[0]?.match(/^saved:(.+)$/)?.[1];
      if (wanted === undefined) return { ok: false, error: 'agent.open takes a saved agent: run("agent.open", ["saved:<name>"])' };
      const fresh = args[1] === "new";
      Promise.all([call<{ savedAgents?: SavedAgent[] }>("saved"), call<Launcher[]>("launchers")]).then(
        ([r, found]) => {
          const agent = (r?.savedAgents ?? []).find((a) => a.name === wanted);
          if (!agent)
            return later({ ok: false, refused: { why: `no saved agent ${wanted}`, fix: "pass a name from savedAgents(): it lists the [[agents]] of config-ade.toml" } });
          if (agent.missing)
            return later({ ok: false, refused: { why: `${agent.name}: its folder is gone (${agent.folder})`, fix: "make the folder again, or remove the agent" } });
          const launcher = found.find((l) => l.id === agent.launcher && l.found);
          if (!launcher)
            return later({ ok: false, refused: { why: `${agent.launcher} has no launcher on this computer`, fix: "install its extension (ctrl+space e) or its CLI, then open the agent again" } });
          const resumed = !fresh && agent.session && !!launcher.resume?.length;
          openAgent({
            launcher,
            command: launcher.command,
            args: launcher.args,
            folder: agent.folder,
            machine: LOCAL,
            name: `${launcher.id} · ${base(agent.folder)}`,
            size: size(),
            resume: resumed ? { saved: agent.name, template: launcher.resume! } : undefined,
          }).then(
            (i) => {
              // Its tab is shown and has the keys: the person asked for it from a view.
              active.set(i);
              screen.set(null);
              viewFocus.set(null);
              post("viewFocus", { key: null });
              later({ ok: true, value: { resumed } });
            },
            (e) => later({ ok: false, error: explain(e) }),
          );
        },
        (e) => later({ ok: false, error: explain(e) }),
      );
      return null;
    }
    // `saved.remove agent <name>` / `saved.remove project <name>`: out of config-ade.toml; its folder and its
    // CLI's session stay. A project's agents stay too, with no project.
    if (name === "saved.remove") {
      const [kind, ...rest] = args;
      const which = rest.join(" ");
      if ((kind !== "agent" && kind !== "project") || !which)
        return { ok: false, error: 'saved.remove takes what and its name: run("saved.remove", ["agent", name]) or ["project", name]' };
      call("savedRemove", { kind, name: which }).then(
        () => later({ ok: true, value: null }),
        (e) => later({ ok: false, error: explain(e) }),
      );
      return null;
    }
    // `open-file <path> [folder]`: the view that said it opens files (the Files extension) gets it.
    if (name === "open-file") {
      if (!args[0]) return { ok: false, error: 'open-file takes a path: run("open-file", [path])' };
      const opener = extCommands().find((c) => c.name === "open-file");
      if (!opener)
        return { ok: false, refused: { why: "no extension here opens files", fix: "install Files (ctrl+space e), then open the file again" } };
      // A closed view runs nothing: its command would go nowhere.
      if (viewsHidden() || hiddenViews().includes(opener.key))
        return { ok: false, refused: { why: `${opener.ext} is closed, and it is what opens files`, fix: "show the views again (ctrl+space g), then open the file" } };
      post("viewCommand", { key: opener.key, name, args });
      return { ok: true, value: null };
    }
    // `processes()` (decision 0160 §8): the host checks the consent and asks the node.
    if (name === "processes") {
      call("processes", { ext }).then(
        (value) => later({ ok: true, value }),
        (e) => {
          const r = refusal(e);
          later(r.refused ? { ok: false, refused: r.refused } : { ok: false, error: r.error ?? explain(e) });
        },
      );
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
    return { ok: false, error: `\`${name}\` is not a command: ${COMMANDS.join(", ")}, new-agent saved:<name>, agent.open saved:<name> [new], saved.remove agent|project <name>, open-file <path>, processes, agent.send <agent> <text> or agent.new <folder>` };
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
        return toggleViews(viewsHidden);
      case "pane.next":
        return cyclePane(1);
      case "pane.prev":
        return cyclePane(-1);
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
    if (k === "]") return cyclePane(1);
    if (k === "[") return cyclePane(-1);
    const map: Record<string, string> = { t: "new-agent", w: "close", e: "extensions", m: "machines", g: "views", ":": "commands", "?": "keys", q: "quit", l: "layout" };
    if (map[k]) runCommand(map[k]);
  });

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
  // A view's own tab has the keys while it is shown (a file opened is typed into at once): nothing else in
  // the tab could take them. Back on an agent's tab they return to the agent.
  let tabView: string | null = null;
  effect(() => {
    const t = current();
    const key = t?.kind === "view" ? (t.viewKey ?? null) : null;
    if (key === tabView) return;
    const was = tabView;
    tabView = key;
    if (key || untracked(viewFocus) === was) {
      viewFocus.set(key);
      post("viewFocus", { key });
    }
  });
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
        <Text numberOfLines={1} style={{ color: C.er }} onPress={() => post("reload", { key: v.key })}>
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
