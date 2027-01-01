// One agent's terminal (decision 0145 §2), for both shells: the terminal's, laid out in cells, and the desktop
// client's, in points (decision 0163).
import * as nsh from "nsh";
import { cleanup, computed, effect, keymap, signal, Text, untracked, View } from "nsh";
import { Terminal } from "nsh/base";
import { ask, call, explain, on, typeTo } from "./orrery.js";
import { attachTerminal, type Elsewhere } from "./attach.js";

/** The terminals, by tab id, drawn at another client's size: their pane says so. */
export const sizedElsewhere = signal<Record<string, boolean>>({});
import { alive, CH, CW, askFrom, desktopCommands, fromNode, LOCAL, pressing, refocus, say, screen, viewFocus, type Tab } from "./state.js";
import { Chip, Close, desktop, ds, IconButton, lookName, palette, SearchField } from "./sdk/ui.js";
import { ANSI_DARK, ANSI_LIGHT, asText, caretShape, caretStyle, cellAt, clipboardWrites, copyAtRelease, colourReplies, colourState, dragStep, findMatches, fittedFontSize, isKey, MATCH_CAP, pathOfUri, quotePath, textBetween, titles, trackModes, urlAt, windowColours, type Caret, type Cell, type DragState, type Match, type Modes, type TermColours } from "./sgr.js";
import { caretLit, caretWake, windowActive } from "./caret.js";

/** The modes a program sets in its output (`trackModes`); a change of what its mouse reads raises `modesRev`. */
function modes(tab: Tab, text: string) {
  if (trackModes(tab, text)) modesRev.update((n) => n + 1);
  tab.takesPaste?.set(!!tab.paste);
}
/** Rises when a program changes what its mouse reads: the terminal reads its modes again. */
export const modesRev = signal(0);
/** `[terminal] copy-on-select` (the desktop reads it: `shell.ts`): a selection let go is copied at once. */
export const copyOnSelect = signal(true);
/** Whether a title says more than its program's name (the desktop sets it): until one does, each is read as it comes. */
export const titleSays: { of: (tab: Tab, title: string) => boolean } = { of: (_, title) => title !== "" };

/** A window's terminal colours now: the old ADE's palette for the look shown, on what the terminal sits on. */
const windowLook = (): TermColours => ({
  ansi: lookName() === "light" ? ANSI_LIGHT : ANSI_DARK,
  fg: palette.ink,
  bg: desktop ? ds.bg : palette.term,
});

/** The font size fitted to nsh's cells (`fittedFontSize`), by the size and family asked for: measured once each. */
const fitted = new Map<string, number>();
/** `look` with its font size moved to one nsh's Terminal keeps on its cells: a window's only. */
function gridLook(look: Record<string, unknown> | undefined): Record<string, unknown> {
  const size = Number(look?.fontSize);
  if (!look || !(size > 0)) return look ?? {};
  const family = String(look.fontFamily ?? "monospace");
  const key = `${size} ${family}`;
  if (!fitted.has(key)) {
    // nsh exports the canvas from its module (it is no global); with none, the size stays as given.
    let c: any;
    fitted.set(key, fittedFontSize(size, family, (font, text) => {
      c ??= new ((nsh as any).OffscreenCanvas ?? (globalThis as any).OffscreenCanvas)(1, 1).getContext("2d");
      c.font = font;
      return c.measureText(text).width;
    }));
  }
  return { ...look, fontSize: fitted.get(key)! };
}

/** The tab whose terminal shows the find row (the desktop's). */
export const findOpen = signal<string | null>(null);
/** What a terminal sends for the find key when that key is a terminal's own (`ctrl+f`, VS Code's): caught there, so the
 *  key opens the row only while a terminal has the keys (a file's ctrl+f stays its own). Empty: none. */
export const findBytes = signal("");
/** The chords the window catches while a terminal has the keys (the desktop's keymap): `windowKeys` leaves them. */
export const windowChords = signal<string[]>([]);
/** Opens the find row over `tab`'s terminal: the palette, the pane's … menu and the keys. */
export function openFind(tab: Tab | undefined) {
  if (!desktop) return say("✗ Find in terminal is in the desktop app; here, use your terminal's own search");
  if (!tab || tab.kind !== "agent" || !tab.terminal) return say("✗ Find works in a session's terminal: show a running session, then try again");
  findOpen.set(tab.id);
}

/**
 * A window's keys nsh 0.6.1's Terminal does not bind, and what each sends (xterm's). Unbound, Shift/Ctrl/Alt+Enter
 * sent nothing (Claude Code reads Meta+Enter, `ESC CR`, as a new line), and Windows' text field acted on the rest
 * itself: Ctrl+Left moved its hidden caret back a word, so every character typed after it was sent again with the
 * text after that caret (`x and`, `y and`…), the field being diffed from its first changed character.
 */
export const windowKeys: [string, string][] = [
  ["shift+enter", "\x1b\r"],
  ["ctrl+enter", "\x1b\r"],
  ["alt+enter", "\x1b\r"],
  ["ctrl+backspace", "\x08"],
  ["ctrl+delete", "\x1b[3;5~"],
  ["shift+delete", "\x1b[3;2~"],
  ["insert", "\x1b[2~"],
  // F1 to F4 in SS3, F5 to F12 in CSI ~ (not F11: nsh reserves it on Windows and Linux for full screen, and a reserved key fails the whole table).
  ...["P", "Q", "R", "S"].map((c, i): [string, string] => [`f${i + 1}`, `\x1bO${c}`]),
  ...([[5, 15], [6, 17], [7, 18], [8, 19], [9, 20], [10, 21], [12, 24]] as const).map(([f, n]): [string, string] => [`f${f}`, `\x1b[${n}~`]),
  // Readline's and Claude Code's undo (Ctrl+_ and Ctrl+/ are both US), Ctrl+] and Ctrl+@ (NUL), named as nsh's
  // keymap names them: a shifted character is `shift+` its key. Ctrl+Space stays the leader's.
  ["ctrl+shift+-", "\x1f"],
  ["ctrl+/", "\x1f"],
  ["ctrl+]", "\x1d"],
  ["ctrl+shift+2", "\x00"],
  // Alt+letter is Meta+letter (bash's alt+b / alt+f by word); Windows' field took it as a menu key and sent nothing.
  ...[..."abcdefghijklmnopqrstuvwxyz"].map((c): [string, string] => [`alt+${c}`, `\x1b${c}`]),
  ...(["shift", "ctrl", "ctrl+shift"] as const).flatMap((mod, i) =>
    (["up:A", "down:B", "right:C", "left:D", "home:H", "end:F"] as const).map((k): [string, string] => [`${mod}+${k.slice(0, -2)}`, `\x1b[1;${[2, 5, 6][i]}${k.slice(-1)}`]),
  ),
];

/** Text pasted or typed for the person, as this tab's program reads it. */
export function forProgram(tab: Pick<Tab, "paste" | "appCursor">, text: string, paste: boolean): string {
  if (paste) {
    const clean = asText(text);
    return clean && tab.paste ? `\x1b[200~${clean}\x1b[201~` : clean;
  }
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
  /** A press on it while its program reads the mouse (the desktop gives its pane the focus back from a web pane beside it);
   *  nsh 0.6.1's Terminal reports no press of its own, so otherwise the first thing typed says so (`onInput`). */
  onPressed?: () => void;
}) {
  const [uw, uh] = p.unit ?? [CW, CH];
  const tab = p.tab();
  const id = tab.id;
  let term: any;
  // Held until the terminal is laid out: written before, a snapshot was drawn into nsh's first 80 by 24 grid and
  // wrapped there, then torn when the grid took the box's size.
  let laid = false;
  let early: string[] = [];
  // Written as it comes: the host sends a terminal's output at most once a frame (`Outbox` in host.rs), the first
  // chunk at once. Held here for a timer instead, every echo waited 16 ms or more, and a flood of chunks starved
  // the timer (nsh frees what a redraw replaced only once the app is idle: one write a chunk held gigabytes).
  const write = (text: string) => {
    term?.write(text);
  };
  // The colours the program set, as the window rewrites them (`windowColours`); a snapshot starts them over.
  let colours = colourState();
  const shape = signal<Caret>("block");
  /** The program asked for focus reports (`?1004`): `ESC[I` / `ESC[O` as it gains and loses the keys. */
  const reportsFocus = signal(false);
  // What the CLI is doing (decision 0151), sent on a change and after every attach.
  /** The last title its program set (`Tab.title`: shown at the next change of state). */
  let titled = "";
  /** Whether the title shown says something, asked once for each: its program may set a new one at every turn of its spinner. */
  let shownSays = { title: "", says: false };
  const says = (title: string) => (shownSays.title === title ? shownSays : (shownSays = { title, says: titleSays.of(tab, title) })).says;
  const report = (s: unknown, a?: unknown) => {
    const now = fromNode(s);
    if (tab.status() !== now) tab.title?.set(titled);
    if (tab.status() !== "exited") tab.status.set(now);
    tab.ask?.set(now === "needs-you" ? askFrom(a) : null);
  };
  /** Another client's size, while it holds: the terminal draws that grid (`style` below). */
  const elsewhere = signal<Elsewhere | null>(null);
  const sub = attachTerminal(
    tab.terminal,
    { ask: (json) => ask(tab.machine, json), on: (kind, cb) => on(kind, (f) => f?.terminal === id && cb(f)) },
    {
      reset: () => {
        colours = colourState();
        shape.set("block");
        // The snapshot sets again the modes still on; `modes` then tells the host of a mouse mode gone.
        Object.assign(tab, { paste: undefined, appCursor: undefined, sgr: undefined, mouseModes: {}, focus: undefined });
        reportsFocus.set(false);
        early = [];
        titled = "";
      },
      output: (raw) => {
        modes(tab, raw);
        for (const t of clipboardWrites(raw)) copy(t);
        const set = titles(raw);
        if (set.length) {
          titled = set[set.length - 1];
          if (tab.title && !says(tab.title()) && titleSays.of(tab, titled)) tab.title.set(titled);
        }
        // nsh's emulator answers the cursor and device queries (CSI 6n, 5n, c) itself, not the colour ones.
        for (const r of colourReplies(raw, windowLook())) typeTo(tab.machine, tab.terminal, r);
        reportsFocus.set(!!(tab as Modes).focus);
        shape.set(caretShape(raw, shape()));
        if (untracked(wants)) caretWake();
        const text = windowColours(colours, raw, windowLook());
        laid ? write(text) : early.push(text);
      },
      state: report,
      exit: () => tab.status.set("exited"),
      sized: (by) => {
        elsewhere.set(by);
        sizedElsewhere.update((m) => ({ ...m, [id]: !!by }));
      },
      failed: (e) => say(`✗ ${tab.name}: ${explain(e)}`),
    },
  );
  // Its component goes only when its tab closes: a hidden terminal stays mounted, and attached.
  cleanup(() => {
    sub.detach();
    sizedElsewhere.update(({ [id]: _, ...rest }) => rest);
  });
  // Attached again when its machine is back or the shell reloads: a new snapshot.
  effect(() => {
    tab.gen();
    sub.attach();
  });
  /** The box in points: another client's grid, letterboxed in the top left, while its size holds.
   *  shortcut: the cell is measured as the box over this client's last columns and rows; a box resized while
   *  another client's size holds can be one cell off until the person types. */
  const size = () => {
    const [w, h] = [p.box().w * uw, p.box().h * uh];
    const by = elsewhere();
    if (!by) return { w, h };
    return { w: Math.min(w, (by.pty.cols * w) / by.mine.cols), h: Math.min(h, (by.pty.rows * h) / by.mine.rows) };
  };
  // The keys come back to the agent whenever nothing else holds them: no view
  // focused, no screen (New agent, Extensions…) and nothing else open.
  // nsh drops a focus request for what is not laid out yet (a terminal just
  // mounted, or shown again) or outside the open panel's scope, so it is asked
  // again after the next layouts.
  const wants = () => p.visible() && (p.focused?.() ?? true) && !viewFocus() && !screen() && findOpen() !== id;
  const focusSoon = () => {
    for (const ms of [0, 50, 200]) setTimeout(() => wants() && term?.focus(), ms);
  };
  effect(() => {
    refocus();
    // Not for a press in the shell: a field it was in would lose the keys, and on a Mac a drag begun here its selection.
    if (wants() && !pressing.now) focusSoon();
  });
  // Focus reports (a window's, `?1004`): the keys here in a focused window is "in". As xterm, turning them on sends
  // nothing; then only a change is sent, so never the same report twice in a row.
  let focusTold: boolean | null = null;
  effect(() => {
    if (!reportsFocus()) return void (focusTold = null);
    const has = wants() && windowActive();
    if (focusTold !== null && has !== focusTold) typeTo(tab.machine, tab.terminal, has ? "\x1b[I" : "\x1b[O");
    focusTold = has;
  });
  // A window's keys nsh 0.6.1's Terminal leaves unbound (`windowKeys`), sent as xterm sends them while it has the keys.
  // shortcut: bound while it should have the keys (`wants`), not while its hidden field has the focus (nsh reports
  // no focus); drop the caret keys when nsh is 0.8 or later (it binds them itself).
  effect(() => {
    if (!wants()) return;
    const binds: Record<string, () => void> = {};
    const taken = windowChords();
    for (const [keys, bytes] of windowKeys) if (!taken.includes(keys)) binds[keys] = () => typed(bytes);
    cleanup(keymap.bind(binds, { when: "always", repeat: true }));
  });
  // A window's mouse, while the program reads it: nsh's Terminal reports none (a press only focuses it, the wheel
  // scrolls its scrollback, a drag selects), so a layer over it takes the pointer and sends the program's reports
  // (`mouse_report` in host.rs). Shift held: the layer lets go, the drag selects.
  let grid = { cols: 0, rows: 0 };
  const lineHeight = Number(p.look?.lineHeight ?? 18);
  const shift = signal(false);
  // Shift pressed or let go arrives as a mouse move where the pointer rests (nsh sends one only while no button is
  // down). On a Mac the terminal lost the keys there: it takes them back at once, in that move. Never later (the old
  // 50 and 200 ms retries): a Shift+click or Shift+drag comes right after Shift, and on a Mac an input focused while
  // a button is down clears the selection (nsh-platform-macos `text_input.rs`), so the retry ended it.
  // A move with a button down changes nothing: putting the mouse layer back under a drag would take its release.
  const shiftNow = (on: boolean, pressed = false) => {
    if (pressed || on === untracked(shift)) return;
    shift.set(on);
    if (wants()) term?.focus();
  };
  let lastMove = "";
  let wheel = 0;
  const send = (kind: string, e: any, button = "left") => {
    const m = e?.modifiers ?? {};
    if (m.shift || !grid.cols || !tab.mouse) return;
    const { w, h } = size();
    const [col, row] = cellAt(e.position?.x ?? 0, e.position?.y ?? 0, w, h, grid.cols, grid.rows, lineHeight);
    // A move within the cell last reported sends nothing (nsh already sends at most one move a frame).
    const moving = kind === "move" || kind === "drag";
    const at = `${kind} ${col} ${row}`;
    if (moving && at === lastMove) return;
    lastMove = moving ? at : "";
    const event = { kind, button, col, row, alt: !!m.alt, ctrl: !!m.control, sgr: !!tab.sgr, motion: tab.motion ?? 0 };
    call<string | null>("mouse", event)
      .then((text) => text && typeTo(tab.machine, tab.terminal, text))
      .catch(() => {});
  };
  // A link in a window's terminal: under the pointer while ctrl (cmd on macOS) is held, it is underlined and a press
  // opens it in the browser or the mail app; only while the program has not taken the mouse (then the click is its).
  // shortcut: read from the live screen's rows: scrolled back into the scrollback, the row under the pointer is not
  // the one read, and a link cut by the line's end opens only its first row's part.
  const mac = String((nsh as any).platform?.os ?? "") === "macos";
  const held = (m: any) => !!(mac ? m?.platform : m?.control);
  const link = signal<{ url: string; x: number; y: number; w: number } | null>(null);
  let asked = 0;
  const hoverLink = (e: any) => {
    const n = ++asked;
    if (!held(e?.modifiers) || !grid.cols || tab.mouse || !term?.text) return link() && link.set(null);
    const { w, h } = size();
    const [col, row] = cellAt(e.position?.x ?? 0, e.position?.y ?? 0, w, h, grid.cols, grid.rows, lineHeight);
    // The ref's text comes back later (it crosses to the view): only the last move's answer counts.
    Promise.resolve(term.text()).then((text: unknown) => {
      if (n !== asked) return;
      const lines = String(text ?? "").split("\n");
      // The screen's rows are the last `rows` lines; fewer lines than rows sit at the top.
      const found = urlAt(lines[Math.max(0, lines.length - grid.rows) + row] ?? "", col);
      if (!found) return link() && link.set(null);
      const cw = w / (grid.cols + 0.5);
      if (link()?.url !== found.url || link()?.x !== found.start * cw)
        link.set({ url: found.url, x: found.start * cw, y: h - grid.rows * lineHeight + row * lineHeight, w: (found.end - found.start) * cw });
    }, () => undefined);
  };
  const openLink = (url: string) => {
    const open = (nsh as any).openUrl as ((u: string) => Promise<unknown>) | undefined;
    if (!open) return say("✗ Links do not open from this Orrery: copy the address into your browser");
    open(url).catch((e: unknown) => say(`✗ ${url} did not open: ${explain(e)}. Copy it into your browser`));
  };
  const linkLayer = () => {
    const l = (modesRev(), !tab.mouse) ? link() : null;
    return l && p.visible() ? (
      <View
        testID={`link:${id}`}
        accessibilityLabel={`Open ${l.url}`}
        tooltip={l.url}
        focusable={false}
        onPress={(e: any) => {
          link.set(null);
          if (held(e?.modifiers)) openLink(l.url);
          else term?.focus();
        }}
        onMouseMove={(e: any) => !held(e?.modifiers) && link.set(null)}
        onMouseLeave={() => link.set(null)}
        style={{ position: "absolute", left: p.box().x * uw + l.x, top: p.box().y * uh + l.y, width: l.w, height: lineHeight, borderBottomWidth: 1, borderColor: palette.ac, cursor: "pointer" }}
      />
    ) : null;
  };
  // A drag over the layer selects text, as it does where the program reads no mouse: the app's own selection (nsh's
  // cannot start under the layer), copied as nsh's is (Ctrl+C, a right click). A press let go in its cell is the
  // program's click, sent at the release. Alt held at the press: the drag is the program's (a split's edge in tmux).
  // shortcut: a column is a character, the rows are the live screen's, and output after the drag leaves the mark
  // where it was; upgrade when nsh's Terminal can be given a selection to show.
  let drag: DragState = { press: null, sel: null };
  let downEvent: any = null;
  const dragSel = signal<DragState["sel"]>(null);
  const cellOf = (e: any): Cell => {
    const { w, h } = size();
    return cellAt(e?.position?.x ?? 0, e?.position?.y ?? 0, w, h, grid.cols, grid.rows, lineHeight);
  };
  const ordered = (s: { a: Cell; b: Cell }): [Cell, Cell] => (s.a[1] < s.b[1] || (s.a[1] === s.b[1] && s.a[0] <= s.b[0]) ? [s.a, s.b] : [s.b, s.a]);
  /** One step of the mouse (`dragStep`): the selection drawn follows, and the program hears its part. */
  const step = (kind: "down" | "move" | "up", e: any, far = false) => {
    const r = dragStep(drag, { kind, cell: cellOf(e), alt: !!e?.modifiers?.alt, held: !!e?.pressedButton, far });
    drag = r.state;
    if (untracked(dragSel) !== drag.sel) dragSel.set(drag.sel);
    for (const k of r.send) k === "click" ? (send("down", downEvent), send("up", e)) : send(k, e, e?.pressedButton ?? "left");
    if (r.take) take();
  };
  const clearSel = () => {
    drag = { ...drag, sel: null };
    dragSel.set(null);
  };
  const pressDown = (e: any) => {
    selected = "";
    lastCopied = "";
    downEvent = e;
    step("down", e);
  };
  // nsh calls onPressUp when the pointer is 10 points from the press (its PRESS_SLOP), the button still down.
  const pressUp = (e: any) => {
    const [a, b] = [downEvent?.position, e?.position];
    step("up", e, !!a && !!b && Math.hypot(b.x - a.x, b.y - a.y) > 10);
  };
  /** The text marked is what Ctrl+C copies (and `copy-on-select`, now). */
  const take = () => {
    const s = drag.sel;
    if (!s) return;
    Promise.resolve(term?.text?.()).then(
      // Blank cells alone stay marked, as in any terminal; there is nothing to copy then.
      (text: unknown) => copyLetGo((selected = textBetween(String(text ?? "").split("\n"), grid.rows, ...ordered(s)))),
      clearSel,
    );
  };
  // Under the mouse layer, so it takes no press: the first row from its cell, the rows between whole, the last to its cell.
  const selShown = () => {
    const s = p.visible() && (modesRev(), tab.mouse) ? dragSel() : null;
    if (!s || !grid.cols) return null;
    const [a, b] = ordered(s);
    const { w, h } = size();
    const cw = w / (grid.cols + 0.5);
    const bar = (key: string, row: number, rows: number, from: number, to: number) => (
      <View testID={`${key}:${id}`} focusable={false} style={{ position: "absolute", left: from * cw, top: h - (grid.rows - row) * lineHeight, width: (to - from + 1) * cw, height: rows * lineHeight, backgroundColor: palette.ac, opacity: 0.35 }} />
    );
    const last = grid.cols - 1;
    return (
      <View testID={`selection:${id}`} focusable={false} style={{ position: "absolute", left: p.box().x * uw, top: p.box().y * uh, width: w, height: h }}>
        {bar("sel-first", a[1], 1, a[0], a[1] === b[1] ? b[0] : last)}
        {b[1] - a[1] > 1 ? bar("sel-mid", a[1] + 1, b[1] - a[1] - 1, 0, last) : null}
        {b[1] > a[1] ? bar("sel-last", b[1], 1, 0, b[0]) : null}
      </View>
    );
  };
  const mouseLayer = () =>
    (modesRev(), tab.mouse) && !shift() ? (
      <View
        testID={`mouse:${id}`}
        focusable={false}
        {...(desktop ? { onFileDrop: dropped } : {})}
        onPressDown={pressDown}
        onPressUp={pressUp}
        // The keys come with the press, as a press on the terminal itself gives them.
        onPress={() => (p.onPressed?.(), term?.focus())}
        // The right button opens no menu here: the program has it, pressed and let go.
        onContextMenu={(e: any) => {
          const copied = copySelection();
          term?.focus();
          if (copied) return;
          send("down", e, "right");
          send("up", e, "right");
        }}
        onMouseMove={(e: any) => {
          if (!e.pressedButton) shiftNow(!!e.modifiers?.shift);
          step("move", e);
        }}
        // A drag is no `onPress`: begun here, it brings the keys as it ends (`focusSoon` waits for no press).
        onMouseUp={(e: any) => {
          if (e?.button !== "left") return;
          if (drag.press) term?.focus();
          step("up", e);
        }}
        // Let go outside, it is not heard: what is marked is taken as the pointer leaves.
        onMouseLeave={() => drag.press && (term?.focus(), take())}
        // A notch is a line; a touchpad's points add up to one. At most 10 reports a turn.
        onWheel={(e: any) => {
          wheel += e.deltaMode === "lines" ? e.delta.y : e.delta.y / lineHeight;
          const n = Math.trunc(wheel);
          wheel -= n;
          for (let i = 0; i < Math.min(Math.abs(n), 10); i++) send(n < 0 ? "wheelUp" : "wheelDown", e);
        }}
        style={{
          position: "absolute",
          left: p.visible() ? p.box().x * uw : -4096 * CW,
          top: p.box().y * uh,
          width: size().w,
          height: size().h,
        }}
      />
    ) : null;
  // ── Find (the desktop's): the terminal's own text (scrollback and screen) searched here. nsh's Terminal 0.6.1 has no
  // way to scroll to a line or mark one, so the current match is outlined only while it is on the screen.
  // shortcut: the outline assumes the view follows the end; scrolled back by hand it sits where the line would be.
  const finding = () => desktop && findOpen() === id;
  const query = signal("");
  const caseOn = signal(false);
  const found = signal<{ matches: Match[]; lines: number; at: number }>({ matches: [], lines: 0, at: -1 });
  let field: any;
  /** Reads the text again (new output counts) and moves `step` matches (0: the first, for a new query). */
  const search = (step: number) => {
    if (!term?.text) return;
    const [q, cs] = [untracked(query), untracked(caseOn)];
    Promise.resolve(term.text()).then((text: unknown) => {
      const lines = String(text ?? "").split("\n");
      const matches = findMatches(lines, q, cs);
      const n = matches.length;
      const was = untracked(found).at;
      found.set({ matches, lines: lines.length, at: !n ? -1 : step === 0 ? 0 : (Math.max(was, 0) + step + n) % n });
    }, () => undefined);
  };
  effect(() => {
    if (!finding()) return;
    query();
    caseOn();
    search(0);
  });
  const closeFind = () => {
    findOpen.set(null);
    query.set("");
    found.set({ matches: [], lines: 0, at: -1 });
  };
  // Enter is the field's (`onSubmit`); shift+enter and esc are the row's while it is open, even in its field.
  effect(() => {
    if (!finding()) return;
    cleanup(keymap.bind({ escape: closeFind, "shift+enter": () => search(-1) }, { when: "always" }));
  });
  const said = () => {
    const f = found();
    if (!query()) return "";
    if (!f.matches.length) return "No results";
    return `${f.at + 1} of ${f.matches.length >= MATCH_CAP ? "10 000+" : f.matches.length}`;
  };
  const FIND_W = 360;
  const findRow = () => (
    <View
      testID={`find:${id}`}
      style={{ position: "absolute", top: p.box().y * uh + 8, left: Math.max(p.box().x * uw, p.box().x * uw + size().w - FIND_W - 14), width: FIND_W, height: 38, flexDirection: "row", alignItems: "center", gap: 4, paddingLeft: 6, paddingRight: 4, backgroundColor: ds.elev, borderWidth: 1, borderColor: ds.hair2, borderRadius: 6, boxShadow: ds.shadow }}
    >
      <SearchField
        autoFocus
        ref={(r: any) => {
          field = r;
          for (const ms of [0, 50]) setTimeout(() => field?.focus?.(), ms);
        }}
        placeholder="Find"
        accessibilityLabel="Find in the terminal"
        value={query()}
        onChange={({ value }: { value: string }) => query.set(value)}
        onSubmit={() => search(1)}
        // The row stays open after enter: its field keeps the keys.
        submitBehavior="submit"
      />
      <Text style={{ numberOfLines: 1, flexShrink: 0, minWidth: 64, fontSize: 12, color: query() && !found().matches.length ? palette.er : palette.d }}>{said()}</Text>
      <Chip
        text="Aa"
        on={caseOn()}
        onPress={() => {
          caseOn.update((v) => !v);
          field?.focus?.();
        }}
      />
      <IconButton icon="arrow-up" label="Previous match" title="Previous (Shift+Enter)" onPress={() => search(-1)} />
      <IconButton icon="arrow-down" label="Next match" title="Next (Enter)" onPress={() => search(1)} />
      <Close onPress={closeFind} />
    </View>
  );
  // Made once each time it opens: its field keeps the keys while what it shows changes.
  const findShown = computed(() => (finding() && p.visible() ? findRow() : null));
  const markShown = () => {
    const f = finding() ? found() : null;
    const m = f?.matches[f.at];
    if (!f || !m || !grid.rows || !p.visible()) return null;
    const row = m.line - Math.max(0, f.lines - grid.rows);
    if (row < 0 || row >= grid.rows) return null;
    const { w, h } = size();
    const cw = w / (grid.cols + 0.5);
    return (
      <View
        testID={`match:${id}`}
        focusable={false}
        style={{ position: "absolute", left: p.box().x * uw + m.start * cw, top: p.box().y * uh + h - grid.rows * lineHeight + row * lineHeight, width: (m.end - m.start) * cw, height: lineHeight, borderRadius: 2, borderWidth: 1, borderColor: palette.ac, backgroundColor: ds.ring }}
      />
    );
  };

  // ── Paste an image, drop files (the desktop's): their paths typed as the session's program reads them ──────────
  const away = () => tab.machine !== LOCAL && (say(`✗ The file is on this computer and ${tab.name} runs on ${tab.machine}: copy it there, then type its path`), true);
  // A line break in a file's name (macOS and Linux allow it) would be Enter without paste mode: a space, one path one line.
  const typePaths = (paths: string[]) => typeTo(tab.machine, tab.terminal, forProgram(tab, paths.map((x) => quotePath(tab.command, x.replace(/[\r\n]+/g, " "))).join(" ") + " ", true));
  // A paste with no text: nsh's Terminal reads the clipboard's text only, so a bracketed paste of nothing is an
  // image (or files) on the clipboard. The host saves the image and the path is typed instead.
  // shortcut: a program that asked for no bracketed paste hears nothing of an empty paste, so it gets no image.
  const pasteImage = () => {
    if (away()) return;
    call<{ path: string | null; comments?: boolean }>("pasteImage").then(
      (r) => {
        if (!r?.path) return say("✗ The clipboard holds no text and no image: copy what to paste first", "mistake");
        typePaths([r.path]);
        if (r.comments) desktopCommands.pasted?.(tab, r.path);
      },
      (e) => say(`✗ The image was not pasted: ${explain(e)}`),
    );
  };
  const dropped = (e: any) => {
    const paths: string[] = (e?.uris ?? []).map(pathOfUri).filter(Boolean);
    if (!paths.length || away()) return;
    typePaths(paths);
    term?.focus();
  };
  // ── The clipboard (a window's), as in Windows Terminal: Ctrl+C copies a selection, else interrupts; a right click
  // copies a selection, else pastes. A program's own copy (OSC 52, Claude Code's) is written too (`output`).
  // shortcut: the selection stays drawn after a copy (nsh 0.6.1 cannot clear it); forgotten here, so the next
  // Ctrl+C interrupts.
  let selected = "";
  const clip = () => (nsh as any).Clipboard;
  // `[terminal] copy-on-select`: a selection let go is copied at once and said, as most terminals do. It stays
  // drawn and `selected`, so Ctrl+C and a right click still copy it.
  let lastCopied = "";
  const copyLetGo = (text: string) => {
    const does = copyAtRelease(text, untracked(copyOnSelect), lastCopied);
    if (!does.copy) return;
    copy(text);
    if (does.say) say("✓ Copied");
    lastCopied = text;
  };
  // shortcut: nsh reports its selection as it changes and no release, so it is copied once it rests 300 ms; a
  // pause in a drag copies what is marked so far. Upgrade when nsh reports the end of a selection.
  let resting: any = null;
  cleanup(() => clearTimeout(resting));
  const selectionChanged = (text: string) => {
    selected = text;
    clearTimeout(resting);
    if (!text) return void (lastCopied = "");
    resting = setTimeout(() => copyLetGo(selected), 300);
  };
  function copy(text: string) {
    Promise.resolve(clip()?.writeText(text)).catch((e: unknown) => say(`✗ Not copied: ${explain(e)}`));
  }
  const copySelection = () => {
    if (!selected) return false;
    copy(selected);
    selected = "";
    clearSel();
    return true;
  };
  const pasteClipboard = () =>
    Promise.resolve(clip()?.readText()).then(
      (t: unknown) => (t ? typed(forProgram(tab, String(t), true)) : pasteImage()),
      (e: unknown) => say(`✗ Not pasted: ${explain(e)}`),
    );
  /** What nsh's Terminal hands over: keys and its own replies as they are; a paste of its own (its paste keys, its menu) cleaned as ours is. */
  const handed = (data: string) => {
    // Cut by position: a pattern over the whole paste keeps a record for each character.
    if (data.length > 12 && data.startsWith("\x1b[200~") && data.endsWith("\x1b[201~")) typed(forProgram(tab, data.slice(6, -6), true));
    else typed(data === "\x1b[200~\x1b[201~" || isKey(data) ? data : asText(data));
  };
  /** What the person typed (`handed`, or a key of `windowKeys`), to the program. */
  function typed(data: string) {
    if (!data) return;
    // nsh's emulator's own answers (cursor position, status, device) come through `onData` too: they are no typing,
    // so a "needs you" holds and the size is not taken back.
    if (/^\x1b\[(?:\d+;\d+R|0n|\?62;22c)$/.test(data)) return void typeTo(tab.machine, tab.terminal, data);
    if (data === "\x03" && copySelection()) return;
    // Typing ends the app's own selection (`dragSel`), as it ends nsh's. Esc only takes it away, as it does nsh's
    // (a Shift+drag's): the program does not hear it, or it would stop an agent's turn.
    if (untracked(dragSel)) {
      clearSel();
      selected = "";
      if (data === "\x1b") return;
    }
    // Ctrl+V pastes, as in Windows Terminal (nsh's Terminal sends it as SYN).
    if (data === "\x16") return void pasteClipboard();
    if (desktop && data && data === untracked(findBytes)) return openFind(tab);
    if (desktop && data === "\x1b[200~\x1b[201~") return pasteImage();
    if (p.onInput?.(data)) return;
    typeTo(tab.machine, tab.terminal, data);
    // Typing takes the size back: the node applies this client's size once it has the keys.
    const mine = sub.typed();
    if (mine && alive(tab.status())) ask(tab.machine, { t: "terminal.resize", terminal: tab.terminal, ...mine }).catch(() => {});
  }

  return (
    <>
    <View
      // The window's selection and right click: nsh reports both to the outermost selectable view around the text
      // (its Terminal's own root takes neither prop), so this box is that view.
      selectable
      onSelectionChange={(e: any) => selectionChanged(String(e?.text ?? ""))}
      // The keys come with it: the pane pressed has the frame, and Enter after a paste is this program's.
      onContextMenu={() => {
        const copied = copySelection();
        term?.focus();
        return copied || (pasteClipboard(), true);
      }}
      // Always laid out at the agent's box, shown or not: a hidden one sits out of sight at the same size.
      // Taken out of the layout instead (`display: none`), nsh shrank it to one row and the program was
      // resized on every change of tab and every panel opened: a full redraw each time for a CLI like
      // Claude Code, and a shell's screen pushed into its scrollback.
      style={{
        position: "absolute",
        left: p.visible() ? p.box().x * uw : -4096 * CW,
        top: p.box().y * uh,
        width: size().w,
        height: size().h,
        opacity: p.visible() ? 1 : 0,
        // The accent, as the app's own drag selection (`selShown`): the system's highlight is another colour.
        selectionColor: palette.ac,
      }}
    >
    <Terminal
      // Shift let go over the terminal: the mouse layer comes back.
      // Ctrl (cmd) held over a link: `linkLayer` underlines it.
      onMouseMove={(e: any) => (shiftNow(!!e.modifiers?.shift, !!e.pressedButton), hoverLink(e))}
      ref={(r: any) => {
        term = r;
        if (wants()) focusSoon();
      }}
      {...(desktop ? { onFileDrop: dropped, testID: `term:${id}` } : {})}
      onData={({ data }: { data: string }) => handed(data)}
      onResize={({ cols, rows }: { cols: number; rows: number }) => {
        grid = { cols, rows };
        if (!laid) {
          laid = true;
          for (const text of early) write(text);
          early = [];
        }
        if (sub.resized({ cols, rows }) && alive(tab.status())) ask(tab.machine, { t: "terminal.resize", terminal: tab.terminal, cols, rows }).catch(() => {});
      }}
      accessibilityLabel={p.tab().name}
      // `lookName()` first: the palette changes in place with the look, so the caret follows it.
      cursorStyle={lookName() ? caretStyle(shape(), wants() && windowActive(), palette.ink, caretLit) : undefined}
      {...gridLook(p.look)}
      style={{ width: size().w, height: size().h }}
    />
    </View>
    {selShown()}
    {mouseLayer()}
    {linkLayer()}
    {markShown()}
    {findShown()}
    </>
  );
}
