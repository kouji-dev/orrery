// The shell's logic, with no drawing: what the node holds as tabs, the views and their asks, the commands and
// the leader's keys. The terminal's shell (`main.tsx`) and the desktop client's (decision 0163 §2) both run it.
import * as nsh from "nsh";
import { effect, signal, untracked, type Signal } from "nsh";
import { call, explain, on, params, post, refusal, request, typeTo } from "./orrery.js";
import {
  LOCAL,
  active,
  base,
  cols,
  current,
  extCommands,
  hiddenViews,
  hostViews,
  jsonViews,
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
  PLAIN,
  desktopCommands,
  type Status,
  type SavedAgent,
  type Tab,
  type ViewInfo,
} from "./state.js";
import { addTab, askToSend, closeTab, named, openAgent, quit, renaming, trackFocus, type Launcher } from "./panels.js";
import { checkMigration } from "./migrate.js";
import { playCue } from "./cue.js";
import { trackMachines } from "./machines.js";
import { cyclePane, enterLayout, showView, syncHidden, toggleViews } from "./layout.js";
import { forProgram } from "./terminal.js";

export type Answer = { ok: true; value?: unknown } | { ok: false; refused?: { why: string; fix: string }; error?: string };
/** What `shell.can <what>` answers true for: `agent.new.prompt` is `agent.new <folder> <prompt>`. */
export const CAN = ["agent.new.prompt"];
/** `agent.new`'s first prompt (`agent.new <folder> <prompt>`): New session reads it once, then clears it. */
export const newPrompt = signal<string | null>(null);
/**
 * `agent.new`'s args: one is the folder (a view from before the prompt; spaces in it kept), two or more are the
 * folder and the prompt (the rest joined with spaces). Blank is none.
 */
export function newArgs(args: string[]): [string | null, string | null] {
  const [folder = "", ...rest] = args;
  return [folder.trim() || null, rest.join(" ").trim() || null];
}
/** The desktop asks before a quit that drops unsaved items; the leader's `q` comes here, as Commands' quit does there. */
export const quitGuard: { ask?: (go: () => void) => void } = {};

/** The shell's commands a view may `run` (decision 0143). */
const COMMANDS = ["new-agent", "close", "extensions", "machines", "settings", "layout", "views", "commands", "keys", "quit", "terminal", "terminal-new", "terminal-split", "welcome", "whats-new", "rename", "pause", "run-all", "restart-service"];

/** What a shell draws with: the tab being closed, its commands, the popup's close, a view's tab. */
export interface Wired {
  closing: Signal<number>;
  runCommand: (what: string) => void;
  closePopup: () => void;
  openView: (key: string, props?: unknown) => Answer;
  /** A view's `run(name, args)`, as the shell answers it (`ext`: who asks; empty for the shell itself). */
  runAsked: (ext: string, name: string, args: string[], later: (r: Answer) => void) => Answer | null;
}

/**
 * A saved agent's tab, shown at once (decision 0162): it goes on with its session when it has one and its launcher
 * resumes; `fresh` starts a new session in the same folder. Never rejects: a refusal says why and the fix.
 */
export function openSaved(wanted: string, fresh: boolean, size: { cols: number; rows: number }): Promise<Answer> {
  return Promise.all([call<{ savedAgents?: SavedAgent[] }>("saved"), call<Launcher[]>("launchers")]).then(
    ([r, found]): Answer | Promise<Answer> => {
      const agent = (r?.savedAgents ?? []).find((a) => a.name === wanted);
      if (!agent) return { ok: false, refused: { why: `no saved agent ${wanted}`, fix: "pass a name from savedAgents(): it lists the [[agents]] of config-ade.toml" } };
      if (agent.missing) return { ok: false, refused: { why: `${agent.name}: its folder is gone (${agent.folder})`, fix: "make the folder again, or remove the agent" } };
      const launcher = found.find((l) => l.id === agent.launcher && l.found);
      if (!launcher)
        return { ok: false, refused: { why: `${agent.launcher} has no launcher on this computer`, fix: "install its extension (ctrl+space e) or its CLI, then open the agent again" } };
      const resumed = !fresh && agent.session && !!launcher.resume?.length;
      return openAgent({
        launcher,
        command: launcher.command,
        args: launcher.args,
        folder: agent.folder,
        machine: LOCAL,
        name: `${launcher.id} · ${base(agent.folder)}`,
        size,
        resume: resumed ? { saved: agent.name, template: launcher.resume! } : undefined,
      }).then(
        (i): Answer => {
          // Its tab is shown and has the keys: the person asked for it.
          active.set(i);
          screen.set(null);
          viewFocus.set(null);
          post("viewFocus", { key: null });
          return { ok: true, value: { resumed } };
        },
        (e): Answer => ({ ok: false, error: explain(e) }),
      );
    },
    (e): Answer => ({ ok: false, error: explain(e) }),
  );
}

/** What one key after the leader does; the desktop's direct chords run the same (`next-tab` is `n`). */
export function leaderKey(k: string, runCommand: (what: string) => void) {
  if (desktopCommands.tab && ((k >= "1" && k <= "9") || k === "n" || k === "p")) return desktopCommands.tab(k);
  if (k >= "1" && k <= "9") return tabs().length >= Number(k) && active.set(Number(k) - 1);
  if (k === "n") return active.update((i) => (tabs().length ? (i + 1) % tabs().length : 0));
  if (k === "p") return active.update((i) => (tabs().length ? (i + tabs().length - 1) % tabs().length : 0));
  if (k === "Escape") return;
  if (k === "]") return cyclePane(1);
  if (k === "[") return cyclePane(-1);
  const map: Record<string, string> = { t: "new-agent", w: "close", e: "extensions", m: "machines", g: "views", ":": "commands", "?": "keys", q: "quit", l: "layout" };
  if (map[k]) runCommand(map[k]);
}

/** Starts the shell's logic, once. `size`: the columns and rows a new agent's terminal gets. */
export function wire(size: () => { cols: number; rows: number }): Wired {
  // OS notifications (`[notifications]` of config-ade.toml): the host says what to show (`notify.show`), nsh
  // shows it, and a press goes back to the host, which goes to that agent. In a window only.
  if (params.window)
    import("nsh").then((m) => {
      type Shown = { id: string; title: string; body?: string; silent?: boolean };
      const n = (m as unknown as { Notifications?: { show(o: Shown): Promise<unknown>; on(e: "press", f: (o: { id: string }) => void): unknown } }).Notifications;
      if (!n) return;
      // A refusal is said once (it used to be swallowed: no notification ever showed, and nothing said why).
      let said = false;
      const told = (e: unknown) => {
        if (!said) say(`✗ Notifications do not show: ${explain(e)}`);
        said = true;
      };
      on("notify.show", (o) => {
        void n.show({ id: String(o?.id ?? ""), title: String(o?.title ?? ""), body: o?.body ? String(o.body) : undefined, silent: o?.silent === true }).catch(told);
        // `[notifications] cue`: Orrery's own sound, the toast silent.
        if (o?.cue) playCue(String(o.cue), Number(o.volume ?? 70));
      });
      try {
        n.on("press", ({ id }) => void call("notifyPress", { id }).catch(() => undefined));
      } catch (e) {
        told(e);
      }
    });
  const closing = signal(0);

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
        // A plain terminal (the desktop's old Terminal dock, gone) is the person's shell: never a tab, never listed.
        for (const t of answer?.terminals ?? [])
          if (!String(t.name ?? "").startsWith(PLAIN)) {
            addTab({ terminal: t.terminal, name: t.name, command: t.command, cwd: t.cwd, state: t.state, ask: t.ask, started: t.started });
          }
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
  // Another client (or this one) renamed a terminal: its tab, or its plain terminal, shows the node's name.
  on("terminal.renamed", (f) => f?.terminal && typeof f.name === "string" && named(String(f.terminal), f.name));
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
    if (t.status() === "needs-you") (t.status.set(t.last ?? "running"), t.ask?.set(null));
  });
  trackMachines(on);
  on("node.lost", () => say("✗ The node went away: agents keep running there; start it with `orrery node up`, then reopen the app."));
  // A shell that starts again (a dev reload) asks for the commands the views declared as they loaded.
  call<{ key: string; ext: string; name: string }[]>("viewCommands").then(
    (list) => extCommands.update((l) => [...l, ...(list ?? []).filter((c) => !l.some((x) => x.key === c.key && x.name === c.name))]),
    () => undefined,
  );
  on("view.ask", (a) => {
    const ask = a?.ask ?? {};
    if (ask.op === "notify") {
      // Named by its extension, so a view's line never passes for the app's own. Its action (checked by the host, the
      // code still in the view) goes to the footer's offer; a press sends the host's id back, which tells that view.
      const text = `${a.ext}: ${String(ask.text ?? "")}`;
      const act = ask.action && typeof ask.action.id === "string" ? ask.action : null;
      if (act && desktopCommands.offer) desktopCommands.offer(text, String(act.label), () => post("noticeAction", { id: act.id }));
      else say(text);
    }
    if (ask.op === "command") extCommands.update((l) => [...l.filter((c) => !(c.key === a.key && c.name === ask.name)), { key: a.key, ext: a.ext, name: ask.name }]);
    if (ask.op === "openTab") answer(a, openView(`${a.ext}:${ask.surface}`, ask.props));
    // A view's tabs call (decision 0184 §5; the host checked the kind and pane are the caller's): `{ ask: "tabs", what,
    // args }`, or the op as the view sent it. The desktop's panes act; the terminal has none.
    const tabsAsk = a?.ask === "tabs" ? { what: a.what, args: a.args } : ask.op === "tabs" ? { what: ask.ask, args: ask.args } : null;
    if (tabsAsk) {
      const hook = desktopCommands.tabs;
      if (!hook) answer(a, { ok: false, error: "panes are the desktop app's" });
      else hook(String(tabsAsk.what ?? ""), tabsAsk.args ?? {}).then((value) => answer(a, { ok: true, value }), (e: unknown) => answer(a, { ok: false, error: explain(e) }));
    }
    if (ask.op === "run") {
      const r = runAsked(String(a.ext ?? ""), String(ask.name ?? ""), Array.isArray(ask.args) ? ask.args.map(String) : [], (later) => answer(a, later));
      if (r) answer(a, r);
    }
    // The host checked `[requires] ui = ["links"]` and the scheme already; opening is the shell's, as a terminal link is.
    if (ask.op === "openUrl") {
      const open = (nsh as any).openUrl as ((u: string) => Promise<unknown>) | undefined;
      if (!open) answer(a, { ok: false, error: "Links do not open from this Orrery: copy the address into your browser" });
      else open(String(ask.url ?? "")).then(() => answer(a, { ok: true }), (e: unknown) => answer(a, { ok: false, error: explain(e) }));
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
      openSaved(wanted, args[1] === "new", size()).then(later);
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
    // `saved.add project <folder>`: into your config-ade.toml, named after the folder; answers `{ name }`.
    if (name === "saved.add") {
      const [kind, ...rest] = args;
      const folder = rest.join(" ").trim();
      if (kind !== "project" || !folder) return { ok: false, error: 'saved.add takes a project\'s folder: run("saved.add", ["project", folder])' };
      call("savedAdd", { folder }).then(
        (value) => later({ ok: true, value }),
        (e) => later({ ok: false, error: explain(e) }),
      );
      return null;
    }
    // `open-file <path> [folder]`: the view that said it opens files (the Files extension) gets it.
    if (name === "open-file") {
      if (!args[0]) return { ok: false, error: 'open-file takes a path: run("open-file", [path])' };
      // The desktop: a file tab of its own, which asks Files to show the file.
      if (desktopCommands.openFile) return desktopCommands.openFile(args[0]), { ok: true, value: null };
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
    // `fs.mkdir <path>`, `fs.rename <from> <to>`, `fs.remove <path>`, `fs.trash <path>` on the focused agent's machine, inside its
    // folder, checked by its node against `[requires] write`; `reveal <path>` on this computer (host `orrery.fs`).
    if (name === "fs.mkdir" || name === "fs.rename" || name === "fs.remove" || name === "fs.trash" || name === "reveal" || name === "open") {
      call("fs", { ext, name, args }).then(
        () => later({ ok: true, value: null }),
        (e) => {
          const r = refusal(e);
          later(r.refused ? { ok: false, refused: r.refused } : { ok: false, error: r.error ?? explain(e) });
        },
      );
      return null;
    }
    // `clipboard <text>`: this computer's clipboard, through nsh's.
    if (name === "clipboard") {
      const text = args[0] ?? "";
      if (!text) return { ok: false, error: 'clipboard takes the text: run("clipboard", [text])' };
      if (text.length > 1_000_000) return { ok: false, refused: { why: "that is more than 1 MB of text", fix: "copy less, or save it to a file" } };
      // Not in the shell's nsh types yet, so reached untyped.
      import("nsh").then(
        (m) => {
          (m as unknown as { Clipboard: { writeText(t: string): unknown } }).Clipboard.writeText(text);
          later({ ok: true, value: null });
        },
        (e) => later({ ok: false, error: explain(e) }),
      );
      return null;
    }
    if (name === "agent.new") {
      const [folder, prompt] = newArgs(args);
      newFolder.set(folder);
      newPrompt.set(prompt);
      runCommand("new-agent");
      return { ok: true, value: null };
    }
    // What this shell takes, asked before a view relies on it: no side effect, and an older shell refuses the name.
    if (name === "shell.can") return { ok: true, value: CAN.includes(args[0] ?? "") };
    if (COMMANDS.includes(name) || name.startsWith("ext:")) {
      runCommand(name);
      return { ok: true, value: null };
    }
    // A command a view declared with `command(...)`: its view gets it. The host checked `[requires] ui = ["run:<name>"]`
    // when the caller is another extension's view. Ok means delivered, not what the handler did.
    const declared = extCommands().find((c) => c.name === name);
    if (declared) {
      if (viewsHidden() || hiddenViews().includes(declared.key))
        return { ok: false, refused: { why: `${declared.ext} is closed, and \`${name}\` is its command`, fix: "show the views again (ctrl+space g), then run it again" } };
      post("viewCommand", { key: declared.key, name, args });
      return { ok: true, value: null };
    }
    return { ok: false, error: `\`${name}\` is not a command, or its extension is not installed or its view not loaded: ${COMMANDS.join(", ")},new-agent saved:<name>, agent.open saved:<name> [new], saved.remove agent|project <name>, saved.add project <folder>, open-file <path>, processes, fs.mkdir <path>, fs.rename <from> <to>, fs.remove <path>, fs.trash <path>, clipboard <text>, reveal <path>, agent.send <agent> <text>, agent.new <folder> [prompt] or shell.can <what>` };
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
        if (desktopCommands.close) return desktopCommands.close();
        closing.set(active());
        return closeTab(active(), true);
      case "extensions":
        return screen.set("extensions");
      case "machines":
        return screen.set("machines");
      // The desktop client's screen (plan 58); the terminal says where the same keys are.
      // Go to a file, an agent, a view or a command, by name (the desktop client's; plan 58).
      case "goto":
        return params.desktop ? screen.set("goto") : say("Go to is in the desktop app; here, ctrl+space : lists the commands.");
      // The desktop's first-run screen and the notes of the update just installed, opened again.
      case "welcome":
      case "whats-new":
        return params.desktop ? screen.set(what) : say("Welcome and What's new are in the desktop app.");
      case "settings":
        return params.desktop ? screen.set("settings") : say("Settings are the keys of config-ade.toml: `orrery ade config --help` lists them.");
      case "layout": {
        // The desktop arranges its panes in a dialog; the terminal's layout mode moves blocks with the keys.
        if (params.desktop) return screen.set("layout");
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
      // The desktop edits the name in place (its rail row or its tab); the terminal asks in a panel.
      case "rename": {
        const t = current();
        if (!t || t.kind === "view") return say("Rename works on an agent: show its tab first.");
        renaming.set(t);
        return params.desktop ? undefined : screen.set("rename");
      }
      // The desktop's Terminal dock is gone (a session is a terminal); kept so an old chord says what to do.
      case "terminal":
      case "terminal-new":
      case "terminal-split":
        return say(params.desktop ? "Each session is a terminal: start a shell with New session (the leader, then t)." : "Plain terminals are in the desktop app; here, open another terminal window beside Orrery.");
      // Stop every running agent, then open them again: the desktop's top bar (its `pause.ts` sets the hook).
      case "pause":
      case "run-all": {
        const hook = desktopCommands.pause;
        return hook ? hook(what) : say("Pause and Run all are in the desktop app; here, stop an agent with ctrl+space w.");
      }
      // Restart an older service now, its sessions continued (decision 0180; the desktop's `heal.ts` sets the hook).
      case "restart-service": {
        const hook = desktopCommands.restartService;
        return hook ? hook() : say("Restart service is in the desktop app; here, stop the service with `orrery node down`.");
      }
    }
  };

  // The leader (decision 0146 §3): the host caught it, then one key.
  // A pressed notification's agent (the host's `terminal.show`), by its terminal's id: any tab, past the ninth too.
  on("terminal.show", (o) => {
    // `terminal` is the tab's id, as the focus post names it (`<machine>/<id>` on another machine).
    const i = tabs().findIndex((t) => t.kind !== "view" && t.id === o?.terminal);
    if (i < 0) return;
    if (desktopCommands.showTerminal) return desktopCommands.showTerminal(tabs()[i]);
    active.set(i);
  });
  on("leader", (l) => {
    if (l?.key == null) return leaderPending.set(true);
    leaderPending.set(false);
    leaderKey(String(l.key), (what) => (what === "quit" && quitGuard.ask ? quitGuard.ask(() => runCommand(what)) : runCommand(what)));
  });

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

  return { closing, runCommand, closePopup, openView, runAsked };
}
