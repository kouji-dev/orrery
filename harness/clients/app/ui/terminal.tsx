// One agent's terminal (decision 0145 §2), for both shells: the terminal's, laid out in cells, and the desktop
// client's, in points (decision 0163).
import { cleanup, effect, signal } from "nsh";
import { Terminal } from "nsh/base";
import { ask, explain, params, subscribe, typeTo } from "./orrery.js";
import { CH, CW, fromNode, layoutMode, refocus, say, screen, viewFocus, type Tab } from "./state.js";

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
/** Rises when a program changes what its mouse reads: the host is told again (`keysToAgent`). */
export const modesRev = signal(0);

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
export function forProgram(tab: Pick<Tab, "paste" | "appCursor">, text: string, paste: boolean): string {
  if (paste) return tab.paste ? `\x1b[200~${text}\x1b[201~` : text;
  return tab.appCursor ? text.replace(/\x1b\[([ABCDHF])/g, "\x1bO$1") : text;
}

/**
 * One agent's terminal: what the node kept, then what it prints (decision
 * 0145 §2); keys go back as `terminal.input`, the size as `terminal.resize`.
 */
export function AgentTerminal(p: {
  tab: () => Tab;
  visible: () => boolean;
  /** Where it is drawn, in `unit`s. */
  box: () => { x: number; y: number; w: number; h: number };
  /** One unit of `box` in points: a cell (the default), or `[1, 1]` on the desktop. */
  unit?: [number, number];
  /** More of nsh's Terminal props (the desktop's font). */
  look?: Record<string, unknown>;
  /** It should have the keys while shown (default: yes); the desktop's dock shares them with the agent. */
  focused?: () => boolean;
  /** Sees what is typed first; `true` keeps it from the program (an exited shell's Enter restarts it). */
  onInput?: (data: string) => boolean | void;
}) {
  const [uw, uh] = p.unit ?? [CW, CH];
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
  const wants = () => p.visible() && (p.focused?.() ?? true) && !viewFocus() && !screen() && !layoutMode();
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
        if (p.onInput?.(data)) return;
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
      {...(p.look ?? {})}
      // Always laid out at the agent's box, shown or not: a hidden one sits out of sight at the same size.
      // Taken out of the layout instead (`display: none`), nsh shrank it to one row and the program was
      // resized on every change of tab and every panel opened: a full redraw each time for a CLI like
      // Claude Code, and a shell's screen pushed into its scrollback.
      style={{
        position: "absolute",
        left: p.visible() ? p.box().x * uw : -4096 * CW,
        top: p.box().y * uh,
        width: p.box().w * uw,
        height: p.box().h * uh,
        opacity: p.visible() ? 1 : 0,
      }}
    />
  );
}
