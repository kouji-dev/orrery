// What a program's colours (SGR) become before nsh's Terminal reads them. Pure, no import: `sgr.test.ts` runs it
// under node.

/** `--ink-3` as a program's foreground: nsh draws a neutral grey as its secondary text. */
const MUTED_FG = "\x1b[38;2;138;139;140m";
export type FaintState = { on: boolean; fg: string; grey: boolean; carry: string };
/** An escape cut by the chunk's end: it waits for its rest. */
function carried(st: { carry: string }, text: string): string {
  text = st.carry + text;
  const cut = text.match(/\x1b(?:\[[0-9;:]*)?$/);
  st.carry = cut ? cut[0] : "";
  return cut ? text.slice(0, cut.index) : text;
}
/**
 * nsh 0.6.1's Terminal draws faint text (SGR 2: a placeholder, a hint) at full strength in a terminal. There
 * the faint text of a neutral colour gets the muted grey as its colour, and its own colour back when faint
 * ends. A window takes `windowColours` instead.
 *
 * shortcut: `38:2::r:g:b` (colons) is not read as a colour, and faint text in a colour stays as bright as
 * nsh draws it; upgrade when nsh draws SGR 2.
 */
export function faint(st: FaintState, text: string): string {
  if (text.includes("\x1bc")) Object.assign(st, { on: false, fg: "39", grey: false });
  text = carried(st, text);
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

/** The caret's shape, blinking unless `steady` (DECSCUSR's even codes). */
export type Caret = "block" | "bar" | "under" | "block steady" | "bar steady" | "under steady";
/** How long the caret is on, then off, while it blinks (xterm's and Windows Terminal's 530 ms). */
export const BLINK_MS = 530;
/** The caret the program last asked for (DECSCUSR `ESC[n q`) in `text`; `was` when it asks nothing. 0 and 1 are a
 *  blinking block (a terminal's default), 2 a steady one, 3 and 4 an underline, 5 and 6 a bar. */
export function caretShape(text: string, was: Caret): Caret {
  const all = [...text.matchAll(/\x1b\[(\d*) q/g)];
  if (!all.length) return was;
  const n = Number(all[all.length - 1][1] || 0);
  const shape = n === 5 || n === 6 ? "bar" : n === 3 || n === 4 ? "under" : "block";
  return n > 0 && n % 2 === 0 ? `${shape} steady` : shape;
}

/**
 * nsh 0.6.1's Terminal draws no caret in a window unless told how (`cursorStyle`): a block its letter shows
 * through while the terminal has the keys, hollow and steady when it does not, a bar or an underline when the
 * program asks. A blinking caret with the keys reads `lit` (only then, so an unfocused terminal never wakes the
 * blink's timer) and is hidden while it is off; opacity alone changes, so the grid is not laid out again.
 * shortcut: a shape cut across chunks is missed; upgrade when nsh draws its own caret.
 */
export function caretStyle(caret: Caret, focused: boolean, ink: string, lit: () => boolean = () => true): Record<string, unknown> {
  const [shape, steady] = caret.split(" ");
  const opacity = focused && !steady && !lit() ? 0 : 1;
  if (shape === "bar") return { backgroundColor: ink, width: 2, opacity };
  if (shape === "under") return { borderBottomWidth: 2, borderColor: ink, opacity };
  return focused ? { backgroundColor: `${ink}99`, opacity } : { borderWidth: 1, borderColor: ink, opacity };
}

/** What a program set in its output that changes what its keys and mouse send. */
export type Modes = {
  paste?: boolean;
  appCursor?: boolean;
  /** It asked for mouse reports (`?1000`, `?1002` or `?1003`), in SGR (`?1006`). */
  mouse?: boolean;
  sgr?: boolean;
  /** The moves it reads: 0 none, 1 with a button held (`?1002`), 2 all (`?1003`). */
  motion?: number;
  mouseModes?: Record<string, boolean | undefined>;
  /** It asked to hear when it gains and loses the keys (`?1004`): `ESC[I` and `ESC[O`. */
  focus?: boolean;
};
/**
 * Reads the modes `text` sets into `m`, the last one said winning; `true` when what the mouse sends changed.
 * shortcut: a mode cut across two chunks is missed (the node's snapshot sets it again on the next attach).
 */
export function trackModes(m: Modes, text: string): boolean {
  const last = (on: string, off: string) => {
    const [a, b] = [text.lastIndexOf(on), text.lastIndexOf(off)];
    return a === b ? undefined : a > b;
  };
  m.paste = last("\x1b[?2004h", "\x1b[?2004l") ?? m.paste;
  m.appCursor = last("\x1b[?1h", "\x1b[?1l") ?? m.appCursor;
  m.focus = last("\x1b[?1004h", "\x1b[?1004l") ?? m.focus;
  const was = [!!m.mouse, !!m.sgr, m.motion ?? 0];
  const levels = (m.mouseModes ??= {});
  for (const k of ["1000", "1002", "1003"]) levels[k] = last(`\x1b[?${k}h`, `\x1b[?${k}l`) ?? levels[k];
  m.mouse = !!(levels["1000"] || levels["1002"] || levels["1003"]);
  m.motion = levels["1003"] ? 2 : levels["1002"] ? 1 : 0;
  m.sgr = last("\x1b[?1006h", "\x1b[?1006l") ?? m.sgr;
  return was[0] !== m.mouse || was[1] !== !!m.sgr || was[2] !== m.motion;
}

/**
 * The cell (from 0) at `x`, `y` points in a window terminal `w` by `h` points showing `cols` by `rows` cells of
 * `lineHeight`: nsh lays the screen's rows at the bottom of the box, and leaves under one cell spare at the right.
 * shortcut: nsh does not say its cell width; `w / (cols + 0.5)` is within half a cell of it at the far right.
 */
export function cellAt(x: number, y: number, w: number, h: number, cols: number, rows: number, lineHeight: number): [number, number] {
  const clamp = (n: number, max: number) => Math.min(Math.max(Math.floor(n), 0), max - 1);
  return [clamp(x / (w / (cols + 0.5)), cols), clamp((y - (h - rows * lineHeight)) / lineHeight, rows)];
}

/**
 * The web or mail link in `line` (a terminal row's text) that covers column `col`, with its first and past-last
 * columns: `http:`, `https:` and `mailto:` only, never `file:` or another scheme. A full stop, comma or closing
 * bracket that ends a sentence is not part of it (a `)` the link opened is).
 * shortcut: a column is a character, so a row with wide characters (CJK, emoji) before the link is off by them.
 */
export function urlAt(line: string, col: number): { url: string; start: number; end: number } | null {
  for (const m of line.matchAll(/\b(?:https?:\/\/|mailto:)[^\s<>"'`]+/gi)) {
    let url = m[0];
    while (/[.,;:!?'")\]}>]$/.test(url) && !(url.endsWith(")") && (url.match(/\(/g)?.length ?? 0) >= (url.match(/\)/g)?.length ?? 0))) url = url.slice(0, -1);
    const start = m.index ?? 0;
    // Inside another link or path (`file:///https://…`): not a link of its own.
    if (start > 0 && /[/:\w]/.test(line[start - 1])) continue;
    const end = start + url.length;
    if (col >= start && col < end && /^(?:https?:\/\/[^/?#\s]+|mailto:[^\s]+)/i.test(url)) return { url, start, end };
  }
  return null;
}

/** A match of the find row: its line (from 0, scrollback first) and its first and past-last columns. */
export type Match = { line: number; start: number; end: number };
/** The most matches counted: a scrollback of a million `e`s stays quick. */
export const MATCH_CAP = 10_000;
/**
 * Every place `query` is in `lines` (the terminal's text, one entry a row), in reading order, plain text (no regex);
 * case ignored unless `caseSensitive`. An empty query finds nothing.
 * shortcut: a column is a character, as in `urlAt`; a row cut by the terminal's width is two lines, so a match across
 * the cut is not found.
 */
export function findMatches(lines: string[], query: string, caseSensitive: boolean): Match[] {
  const out: Match[] = [];
  if (!query) return out;
  const q = caseSensitive ? query : query.toLowerCase();
  for (let line = 0; line < lines.length && out.length < MATCH_CAP; line++) {
    const text = caseSensitive ? lines[line] : lines[line].toLowerCase();
    for (let at = text.indexOf(q); at >= 0 && out.length < MATCH_CAP; at = text.indexOf(q, at + q.length)) out.push({ line, start: at, end: at + q.length });
  }
  return out;
}

/** The local path a dropped file's `file:` URL names: `file:///C:/a%20b.png` is `C:\a b.png`, `file:///home/a` `/home/a`. */
export function pathOfUri(uri: string): string {
  const m = /^file:\/\/([^/]*)(\/.*)?$/i.exec(uri);
  if (!m) return uri;
  const path = decodeURIComponent(m[2] ?? "");
  // A share (`file://server/s/a`) is `\\server\s\a`; a drive (`/C:/…`) is Windows', its separators too.
  if (m[1] && m[1].toLowerCase() !== "localhost") return `\\\\${m[1]}${path.replace(/\//g, "\\")}`;
  return /^\/[a-z]:/i.test(path) ? path.slice(1).replace(/\//g, "\\") : path;
}

/**
 * `path` typed into a terminal running `command`, as its program reads one argument: PowerShell's single quotes, cmd's
 * double quotes, a POSIX shell's single quotes; an agent CLI (anything else) gets the path as the old ADE pasted it,
 * in double quotes only when it has a space.
 */
export function quotePath(command: string, path: string): string {
  const name = command.trim().split(/[\\/]/).pop()!.toLowerCase().replace(/\.exe$/, "");
  const plain = /^[\w\-.:\\/~+=@,]+$/.test(path);
  if (["pwsh", "powershell"].includes(name)) return plain ? path : `'${path.replace(/'/g, "''")}'`;
  if (name === "cmd") return plain ? path : `"${path}"`;
  if (["bash", "sh", "zsh", "fish", "dash", "ksh", "nu", "wsl"].includes(name)) return plain ? path : `'${path.replace(/'/g, `'\\''`)}'`;
  return path === "" || /\s/.test(path) ? `"${path.replace(/"/g, '\\"')}"` : path;
}

type Rgb = [number, number, number];
/** The 16 colours, then the default foreground and the background the terminal sits on, as `#rrggbb`. */
export type TermColours = { ansi: readonly string[]; fg: string; bg: string };
/** The old ADE's terminal colours (the graphite and paper tokens' hues), so a session reads as it did there. */
export const ANSI_DARK = [
  "#17181a", "#e06c7a", "#57c98a", "#d9a441", "#5e9cf5", "#b082f7", "#3fb6c4", "#b0b1b3",
  "#68696b", "#ef8a95", "#7fd7a5", "#e6bc6b", "#85b4f8", "#c9a8f5", "#6cc9d4", "#dee0e2",
] as const;
export const ANSI_LIGHT = [
  "#3b3b3b", "#bf4240", "#1e7d3e", "#996100", "#1c6dc8", "#752cb3", "#00788b", "#6e6e6e",
  "#515151", "#a83234", "#146b33", "#7a4d00", "#1a5da8", "#8d4dcc", "#006277", "#3b3b3b",
] as const;
export type ColourState = { dim: boolean; fg: Rgb | null; bg: Rgb | null; dimmed: boolean; carry: string };
export const colourState = (): ColourState => ({ dim: false, fg: null, bg: null, dimmed: false, carry: "" });

const hex = (s: string): Rgb => [1, 3, 5].map((i) => parseInt(s.slice(i, i + 2), 16)) as Rgb;
/** xterm's 256 colours past the 16 (nsh's own table): a 6×6×6 cube, then 24 greys. */
function indexed(n: number, c: TermColours): Rgb {
  if (n < 16) return hex(c.ansi[n]);
  if (n < 232) {
    const l = (v: number) => (v === 0 ? 0 : 55 + v * 40);
    const k = n - 16;
    return [l(Math.floor(k / 36)), l(Math.floor(k / 6) % 6), l(k % 6)];
  }
  const v = 8 + (n - 232) * 10;
  return [v, v, v];
}
const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v || 0)));
const rgb = (code: 38 | 48, [r, g, b]: Rgb) => `${code};2;${r};${g};${b}`;

/**
 * The window's colours: nsh 0.6.1 marks faint text with an opacity its window drops (a text run keeps no
 * opacity), draws the 16 colours in VS Code's palette, and reads `38:2::r:g:b` and `58;…` wrong. So every
 * colour goes in as truecolour (the 16 from `c.ansi`), faint text gets its colour blended halfway to its
 * background (Windows Terminal's dim), and the underline colour is dropped.
 */
export function windowColours(st: ColourState, text: string, c: TermColours): string {
  if (text.includes("\x1bc")) Object.assign(st, colourState(), { carry: st.carry });
  text = carried(st, text);
  return text.replace(/\x1b\[([0-9;:]*)m/g, (_seq: string, body: string) => {
    const ps = body === "" ? ["0"] : body.split(";");
    const out: string[] = [];
    for (let i = 0; i < ps.length; i++) {
      const sub = ps[i].split(":");
      const n = Number(sub[0] || 0);
      if (n === 0) Object.assign(st, { dim: false, fg: null, bg: null });
      else if (n === 2) st.dim = true;
      else if (n === 21 || n === 22) st.dim = false;
      if ((n >= 30 && n <= 37) || (n >= 90 && n <= 97)) {
        st.fg = indexed(n - (n >= 90 ? 82 : 30), c);
        out.push(rgb(38, st.fg));
      } else if ((n >= 40 && n <= 47) || (n >= 100 && n <= 107)) {
        st.bg = indexed(n - (n >= 100 ? 92 : 40), c);
        out.push(rgb(48, st.bg));
      } else if (n === 38 || n === 48 || n === 58) {
        // `38;5;n`, `38;2;r;g;b`, or one parameter in colons: `38:5:n`, `38:2::r:g:b`, `38:2:r:g:b`.
        let kind: string, args: string[];
        if (sub.length > 1) {
          kind = sub[1];
          args = kind === "2" && sub.length > 5 ? sub.slice(3, 6) : sub.slice(2);
        } else {
          kind = ps[i + 1];
          const take = kind === "5" ? 1 : kind === "2" ? 3 : 0;
          args = ps.slice(i + 2, i + 2 + take);
          i += kind === "5" || kind === "2" ? 1 + take : 0;
        }
        const colour: Rgb | null =
          kind === "5" ? indexed(clamp(Number(args[0])), c) : kind === "2" ? (args.map((a) => clamp(Number(a))).concat(0, 0, 0).slice(0, 3) as Rgb) : null;
        if (!colour || n === 58) continue;
        if (n === 38) st.fg = colour;
        else st.bg = colour;
        out.push(rgb(n, colour));
      } else if (n === 39) {
        st.fg = null;
        out.push("39");
      } else if (n === 49) {
        st.bg = null;
        out.push("49");
      } else out.push(ps[i]);
    }
    if (st.dim) {
      const [f, b] = [st.fg ?? hex(c.fg), st.bg ?? hex(c.bg)];
      out.push(rgb(38, f.map((v, k) => Math.round((v + b[k]) / 2)) as Rgb));
      st.dimmed = true;
    } else if (st.dimmed) {
      st.dimmed = false;
      out.push(st.fg ? rgb(38, st.fg) : "39");
    }
    // Nothing left (only an underline colour): an empty `ESC[m` would reset everything.
    return out.length ? `\x1b[${out.join(";")}m` : "";
  });
}

const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/** Base64 to text (UTF-8); null when it is not base64 or not UTF-8. No `atob` or `TextDecoder` in every runtime. */
export function fromBase64(b64: string): string | null {
  const s = b64.replace(/=+$/, "");
  let bits = 0;
  let acc = 0;
  let hex = "";
  for (const ch of s) {
    const v = B64.indexOf(ch);
    if (v < 0) return null;
    acc = (acc << 6) | v;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      hex += "%" + ((acc >> bits) & 0xff).toString(16).padStart(2, "0");
    }
  }
  try {
    return decodeURIComponent(hex);
  } catch {
    return null;
  }
}

/**
 * The texts a program put on the clipboard in `text` (OSC 52, `ESC ] 52 ; <where> ; <base64>` ended by BEL or ST),
 * as Claude Code does when it copies. A query (`?`) or a clear (empty) is not a write.
 * shortcut: a sequence cut across two chunks is missed; the node holds one whole up to its HOLD_MAX.
 */
export function clipboardWrites(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/\x1b\]52;[^;\x07\x1b]*;([A-Za-z0-9+/=]*)(?:\x07|\x1b\\)/g)) {
    const t = m[1] ? fromBase64(m[1]) : null;
    if (t) out.push(t);
  }
  return out;
}

/** `#rrggbb` (or `#rgb`) as xterm answers a colour query, `rgb:rrrr/gggg/bbbb` (each byte twice); null for another form. */
export function oscRgb(css: string): string | null {
  const h = css.trim().toLowerCase().replace(/^#([0-9a-f])([0-9a-f])([0-9a-f])$/, "#$1$1$2$2$3$3");
  if (!/^#[0-9a-f]{6}$/.test(h)) return null;
  return "rgb:" + [1, 3, 5].map((i) => h.slice(i, i + 2).repeat(2)).join("/");
}

/**
 * The answers to the colour queries in `text` (OSC 10 the foreground, OSC 11 the background: `ESC]10;?`), each with
 * the query's own terminator (BEL or ST), as Claude Code and Codex ask to tell a dark background from a light one.
 * shortcut: a query cut across two chunks is not answered (the program falls back to its default); hold the tail
 * as `carried` does if one is seen missed.
 */
export function colourReplies(text: string, c: { fg: string; bg: string }): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/\x1b\](1[01]);\?(\x07|\x1b\\)/g)) {
    const rgb = oscRgb(m[1] === "10" ? c.fg : c.bg);
    if (rgb) out.push(`\x1b]${m[1]};${rgb}${m[2]}`);
  }
  return out;
}
