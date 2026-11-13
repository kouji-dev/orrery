/**
 * Rows of classed runs (`@getorrery/cells`) painted as Ink `<Text>` — the port of
 * the ratatui client's `paint.rs`.
 *
 * The elements decide what goes in every cell (decision 0007); this module
 * only says what each class looks like in a terminal, per theme:
 *
 * - **graphite** — the design's dark palette, in truecolor;
 * - **paper** — its light palette;
 * - **ansi-16** — the roles on the terminal's own sixteen colours;
 * - **mono** — no hue at all: faint, bold, italic, underline, strikethrough, inverse.
 *
 * Classes cascade in the design stylesheet's order, so `b ac` is the accent in
 * bold and `chip er` is a chip. One character is one cell, as the design
 * forces it.
 */

import { GRAPHITE, PAPER, type Palette } from "./palette.js";
import { Text } from "ink";
import type { ReactElement } from "react";

import { type Line, el, hfit, printable } from "@getorrery/cells";

import type { Cell } from "@getorrery/anim";

import { type Anims, PIXEL, isReduced, markCells, parseMarker } from "./mark.js";

export { PIXEL };

/** The spinner's frames, 140 ms each. */
export const SPIN = ["·", "✢", "✳", "∗", "✻", "✽"];

/** The spinner's glyph at `now`, the `at`-th on its row; under reduced motion always `✻`. */
function spinGlyph(now: number, at: number): string {
  return isReduced() ? "✻" : SPIN[(Math.floor(now / 140) + at) % SPIN.length]!;
}

/** Motion and screen-reader settings, from what the host writes for `[ui] motion` and `[ui] screenReader` (decision 0003). */
export interface Access {
  reducedMotion: boolean;
  screenReader: boolean;
}

/** `ORRERY_SCREEN_READER` and `ORRERY_REDUCED_MOTION`: `1`, `true`, `yes` or `on`. A screen reader implies reduced motion. */
export function accessFrom(env: NodeJS.ProcessEnv = process.env): Access {
  const on = (k: string): boolean => ["1", "true", "yes", "on"].includes((env[k] ?? "").trim().toLowerCase());
  const screenReader = on("ORRERY_SCREEN_READER");
  return { reducedMotion: screenReader || on("ORRERY_REDUCED_MOTION"), screenReader };
}

/** Which palette. */
export type ThemeKind = "graphite" | "paper" | "ansi-16" | "mono";

/** Every theme, by its config name. */
export const THEME_KINDS: readonly ThemeKind[] = ["graphite", "paper", "ansi-16", "mono"];

/** A theme by its config name: `graphite`, `paper`, `ansi-16` (or `ansi16`), `mono`. */
export function themeNamed(name: string | undefined | null): ThemeKind | null {
  switch (name) {
    case "graphite":
    case "paper":
    case "mono":
      return name;
    case "ansi-16":
    case "ansi16":
      return "ansi-16";
    default:
      return null;
  }
}

/**
 * The palette this terminal gets (decision 0007): `ORRERY_THEME` when set;
 * mono under `NO_COLOR` or `TERM=dumb`; the design's truecolor graphite
 * otherwise — as the ratatui client's `detect_theme`.
 */
/**
 * The escapes that make a palette the terminal's default background and
 * foreground (OSC 11 / OSC 10), or give the terminal's own back (OSC 111 /
 * OSC 110), as the ratatui client's `default_colours` (decision 0017). Only
 * paper sets them: graphite draws on the terminal's own background.
 */
export function defaultColours(kind: ThemeKind): string {
  return kind === "paper" ? "\x1b]11;#f2f2f2\x07\x1b]10;#3b3b3b\x07" : "\x1b]111\x07\x1b]110\x07";
}

/** Whether this process set the terminal's default colours, and owes them back. */
let coloured = false;

/** Make the terminal's default colours follow the palette; a change only. */
export function followPalette(kind: ThemeKind, write: (s: string) => void): void {
  const paper = kind === "paper";
  if (paper === coloured) return;
  coloured = paper;
  write(defaultColours(kind));
}

/** Give the terminal's own colours back, if this process set them. */
export function restoreColours(write: (s: string) => void): void {
  if (!coloured) return;
  coloured = false;
  write(defaultColours("graphite"));
}

export function detectTheme(env: NodeJS.ProcessEnv = process.env): ThemeKind {
  // A screen reader gets words for marks: never colour as the only signal.
  if (accessFrom(env).screenReader) return "mono";
  const named = themeNamed(env["ORRERY_THEME"]);
  if (named) return named;
  if (env["NO_COLOR"] !== undefined || env["TERM"] === "dumb") return "mono";
  return "graphite";
}

type Rgb = Palette;

function hex(c: number): string {
  return `#${c.toString(16).padStart(6, "0")}`;
}

/** `c` at `a` over `bg`: a translucent colour, flattened. */
function mix(c: number, bg: number, a: number): number {
  const ch = (shift: number) => {
    const x = (c >> shift) & 0xff;
    const y = (bg >> shift) & 0xff;
    return Math.round(y + (x - y) * a) & 0xff;
  };
  return (ch(16) << 16) | (ch(8) << 8) | ch(0);
}

/** How a run looks: Ink `<Text>` props. */
export interface Look {
  color?: string;
  backgroundColor?: string;
  bold?: boolean;
  dimColor?: boolean;
  italic?: boolean;
  underline?: boolean;
  strikethrough?: boolean;
  inverse?: boolean;
}

function has(cls: string, k: string): boolean {
  return cls.split(/\s+/).includes(k);
}

/** Whether blinking things are in their bright half. */
function lit(now: number, period: number): boolean {
  return isReduced() || now % period < period / 2;
}

function truecolor(p: Rgb, cls: string, now: number): Look {
  let fg = p.ink;
  let bg: number | null = null;
  const st: Look = {};
  for (const [k, c] of [
    ["i", p.ink],
    ["b", p.ink],
    ["d2", p.ink2],
    ["d", p.ink3],
    ["dd", p.ink4],
  ] as const) {
    if (has(cls, k)) fg = c;
  }
  if (has(cls, "b")) st.bold = true;
  for (const [k, c] of [
    ["ok", p.ok],
    ["er", p.er],
    ["at", p.at],
    ["lv", p.lv],
    ["ch", p.ch],
    ["ac", p.ac],
    // Fenced code: keyword, string, number, comment.
    ["ck", p.ac],
    ["cs", p.ok],
    ["cn", p.at],
    ["cc", p.ink3],
  ] as const) {
    if (has(cls, k)) fg = c;
  }
  if (has(cls, "it") || has(cls, "cc")) st.italic = true;
  if (has(cls, "u")) st.underline = true;
  if (has(cls, "st")) st.strikethrough = true;
  if (has(cls, "bgp")) bg = p.panel2;
  if (has(cls, "code")) {
    fg = p.ac;
    bg = p.panel3;
  }
  if (has(cls, "sel")) bg = mix(p.accent, p.bg, 0.12);
  if (has(cls, "chip")) {
    bg = p.panel3;
    fg = p.ink;
  }
  if (has(cls, "sel2")) {
    bg = p.ink2;
    fg = p.bg;
  }
  if (has(cls, "btn")) {
    bg = p.fill;
    fg = p.on;
  }
  if (has(cls, "addb")) {
    bg = p.addBg === 0 ? mix(p.ok, p.bg, 0.12) : p.addBg;
    fg = p.addInk;
  }
  if (has(cls, "delb")) {
    bg = p.delBg === 0 ? mix(p.er, p.bg, 0.12) : p.delBg;
    fg = p.delInk;
  }
  if (has(cls, "hl")) {
    bg = mix(p.at, p.bg, 0.55);
    fg = p.ink;
  }
  if (has(cls, "hl2")) bg = mix(p.at, p.bg, 0.22);
  // Inverse keeps its hue: `inv ok` is green behind the text (the switcher's
  // open view, decision 0033 §2); plain `inv` is ink.
  if (has(cls, "inv")) {
    bg = fg;
    fg = p.bg;
  }
  if (has(cls, "blink") && !lit(now, 1000)) fg = mix(fg, p.bg, 0.25);
  // The caret, drawn because this client has no terminal cursor to put
  // there. Steady: a blinking one redraws the input every second (decision 0018).
  if (has(cls, "cur")) bg = p.ink2;
  // A raster's pixels (decision 0090): their own colours, whatever the theme.
  const px = pixel(cls);
  if (px.fg !== undefined) fg = px.fg;
  if (px.bg !== undefined) bg = px.bg;
  st.color = hex(fg);
  if (bg !== null) st.backgroundColor = hex(bg);
  return st;
}

/** `fg#rrggbb` and `bg#rrggbb`: a colour the sender chose, as a raster's pixels carry. */
function pixel(cls: string): { fg?: number; bg?: number } {
  const out: { fg?: number; bg?: number } = {};
  for (const c of cls.split(/\s+/)) {
    if (c.startsWith("fg#")) out.fg = Number.parseInt(c.slice(3), 16);
    else if (c.startsWith("bg#")) out.bg = Number.parseInt(c.slice(3), 16);
  }
  return out;
}

function ansi(cls: string, now: number): Look {
  const st: Look = {};
  let fg: string | undefined;
  let bg: string | undefined;
  if (has(cls, "d")) st.dimColor = true;
  if (has(cls, "dd")) fg = "gray";
  if (has(cls, "b")) st.bold = true;
  for (const [k, c] of [
    ["ok", "green"],
    ["er", "red"],
    ["at", "yellow"],
    ["lv", "cyan"],
    ["ch", "blue"],
    ["ac", "magenta"],
    ["ck", "magenta"],
    ["cs", "green"],
    ["cn", "yellow"],
    ["cc", "gray"],
  ] as const) {
    if (has(cls, k)) fg = c;
  }
  if (has(cls, "it") || has(cls, "cc")) st.italic = true;
  if (has(cls, "u")) st.underline = true;
  if (has(cls, "st")) st.strikethrough = true;
  if (has(cls, "code")) fg = "magenta";
  if (has(cls, "sel") || has(cls, "chip")) bg = "gray";
  if (has(cls, "sel2")) {
    bg = "white";
    fg = "black";
  }
  if (has(cls, "btn")) {
    bg = "magenta";
    fg = "black";
  }
  if (has(cls, "addb")) fg = "green";
  if (has(cls, "delb")) fg = "red";
  if (has(cls, "hl")) {
    bg = "yellow";
    fg = "black";
  }
  if (has(cls, "hl2")) st.underline = true;
  if (has(cls, "inv") || has(cls, "cur")) st.inverse = true;
  if (has(cls, "blink") && !lit(now, 1000)) st.dimColor = true;
  // Pixels keep their colour: the terminal maps it to its sixteen.
  const px = pixel(cls);
  if (px.fg !== undefined) fg = hex(px.fg);
  if (px.bg !== undefined) bg = hex(px.bg);
  if (fg !== undefined) st.color = fg;
  if (bg !== undefined) st.backgroundColor = bg;
  return st;
}

function mono(cls: string, now: number): Look {
  const st: Look = {};
  // The cells draw fenced code in mono as `b` and `d it`; `ck` / `cc` reach here only from another sender.
  if (has(cls, "d") || has(cls, "dd") || has(cls, "cc")) st.dimColor = true;
  if (has(cls, "b") || has(cls, "ck")) st.bold = true;
  if (has(cls, "it") || has(cls, "cc")) st.italic = true;
  if (has(cls, "u") || has(cls, "hl2")) st.underline = true;
  if (has(cls, "st")) st.strikethrough = true;
  if (["sel", "inv", "btn", "hl", "sel2"].some((k) => has(cls, k)) || has(cls, "cur")) {
    delete st.dimColor;
    st.inverse = true;
  }
  return st;
}

/** The look of a set of classes in a theme. */
export function styleOf(kind: ThemeKind, cls: string, now = 0): Look {
  switch (kind) {
    case "graphite":
      return truecolor(GRAPHITE, cls, now);
    case "paper":
      return truecolor(PAPER, cls, now);
    case "ansi-16":
      return ansi(cls, now);
    case "mono":
      return mono(cls, now);
  }
}

/** The ANSI SGR sequence for a look: what `paint` writes outside Ink. */
function sgr(l: Look): string {
  const codes: string[] = [];
  if (l.bold) codes.push("1");
  if (l.dimColor) codes.push("2");
  if (l.italic) codes.push("3");
  if (l.underline) codes.push("4");
  if (l.strikethrough) codes.push("9");
  if (l.inverse) codes.push("7");
  const col = (c: string, bg: boolean): string | null => {
    if (c.startsWith("#")) {
      const n = Number.parseInt(c.slice(1), 16);
      return `${bg ? 48 : 38};2;${(n >> 16) & 0xff};${(n >> 8) & 0xff};${n & 0xff}`;
    }
    const names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
    if (c === "gray") return bg ? "100" : "90";
    const i = names.indexOf(c);
    return i < 0 ? null : String((bg ? 40 : 30) + i);
  };
  if (l.color) {
    const c = col(l.color, false);
    if (c) codes.push(c);
  }
  if (l.backgroundColor) {
    const c = col(l.backgroundColor, true);
    if (c) codes.push(c);
  }
  return codes.length > 0 ? `\x1b[${codes.join(";")}m` : "";
}

/** Rows painted as ANSI text: for what is printed to the normal screen (the exit summary). */
export function paint(rows: Line[], kind: ThemeKind): string {
  return rows
    .map((l) =>
      l
        .map((s) => {
          if (s.k !== "t" || s.text === "") return s.k === "blank" ? " ".repeat(s.w) : s.k === "px" ? "  " : s.k === "spin" ? "✻" : "";
          const on = sgr(styleOf(kind, s.cls));
          return on === "" ? printable(s.text) : `${on}${printable(s.text)}\x1b[0m`;
        })
        .join("")
        .replace(/\s+$/, ""),
    )
    .join("\n");
}

/** The mark's cells (`mark.ts` chose how: blank for an image to be drawn over, the sprite, or the glyph). */
function cells(cs: Cell[], key: number, ink?: string): ReactElement[] {
  if (cs.every((c) => c.ch === " " && c.fg === undefined && c.bg === undefined)) return [<Text key={key}>{" ".repeat(cs.length)}</Text>];
  return cs.map((c, j) => (
    <Text key={`${key}.${j}`} color={c.fg !== undefined ? hex(c.fg) : ink} backgroundColor={c.bg !== undefined ? hex(c.bg) : undefined}>
      {c.ch}
    </Text>
  ));
}

/** What a row marker at its head asks for: a theme preview. */
export const PREVIEW = "\u{E020}";

/**
 * One row: `line` cut to `w` cells and painted. A row whose first run is a
 * preview marker (`\u{E020}<theme>`, class `preview`) is painted in that theme.
 */
/**
 * What `Row` would draw for these rows at `now`, as one string: two frames with
 * the same key look the same. The idle clock redraws only when the key moves,
 * because a fullscreen Ink frame is written whole — a redraw of an unchanged
 * screen still flashes the terminal (decision 0018).
 */
export function frameKey(rows: readonly Line[], w: number, kind: ThemeKind, now: number, anims?: Anims): string {
  const out: string[] = [kind, String(w)];
  for (const line of rows) {
    let spinAt = 0;
    for (const s of hfit(line, w)) {
      switch (s.k) {
        case "t":
          if (s.cls.startsWith(PIXEL)) {
            const m = parseMarker(s.cls)!;
            out.push(JSON.stringify(markCells(anims, kind, m.anim, m.state, now, m.row, Array.from(s.text).length, m.rows)));
          } else out.push(s.text, s.cls, has(s.cls, "blink") ? String(lit(now, 1000)) : "");
          break;
        case "spin":
          out.push(spinGlyph(now, spinAt));
          spinAt += 1;
          break;
        case "px":
          out.push(JSON.stringify(markCells(anims, kind, s.anim, s.state, now, 0, 2, 1)));
          break;
        case "blank":
          out.push(String(s.w));
          break;
      }
    }
    out.push("\n");
  }
  return out.join("\u0000");
}

export function Row({ line, w, kind, now, anims }: { line: Line; w: number; kind: ThemeKind; now: number; anims?: Anims }): ReactElement {
  let k = kind;
  let l = line;
  const head = l[0];
  if (head?.k === "t" && head.cls === "preview" && head.text.startsWith(PREVIEW)) {
    k = themeNamed(head.text.slice(PREVIEW.length)) ?? kind;
    l = l.slice(1);
  }
  const cut = hfit(l, w);
  let spinAt = 0;
  const kids: ReactElement[] = [];
  cut.forEach((s, i) => {
    switch (s.k) {
      case "t":
        if (s.cls.startsWith(PIXEL)) {
          const m = parseMarker(s.cls)!;
          kids.push(...cells(markCells(anims, k, m.anim, m.state, now, m.row, Array.from(s.text).length, m.rows), i));
        } else if (s.text !== "") kids.push(<Text key={i} {...styleOf(k, s.cls, now)}>{printable(s.text)}</Text>);
        break;
      case "spin": {
        const f = spinGlyph(now, spinAt);
        spinAt += 1;
        kids.push(<Text key={i} {...styleOf(k, s.cls, now)}>{f}</Text>);
        break;
      }
      case "px":
        // The 2-cell mark; mono never reaches here (the element says the word).
        kids.push(...cells(markCells(anims, k, s.anim, s.state, now, 0, 2, 1), i, styleOf(k, el.stateClass(s.state)).color));
        break;
      case "blank":
        kids.push(<Text key={i}>{" ".repeat(s.w)}</Text>);
        break;
    }
  });
  return <Text wrap="truncate">{kids.length > 0 ? kids : " "}</Text>;
}
