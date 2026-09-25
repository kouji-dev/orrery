/**
 * Rows of classed runs (`@orrery/cells`) painted as Ink `<Text>` — the port of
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

import { Text } from "ink";
import type { ReactElement } from "react";

import { type Line, hfit } from "@orrery/cells";

import { type PixelCell, markRow, markTiny } from "./pixel.js";

/** The spinner's frames, 140 ms each. */
export const SPIN = ["·", "✢", "✳", "∗", "✻", "✽"];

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
export function detectTheme(env: NodeJS.ProcessEnv = process.env): ThemeKind {
  const named = themeNamed(env["ORRERY_THEME"]);
  if (named) return named;
  if (env["NO_COLOR"] !== undefined || env["TERM"] === "dumb") return "mono";
  return "graphite";
}

interface Rgb {
  bg: number;
  ink: number;
  ink2: number;
  ink3: number;
  ink4: number;
  ok: number;
  er: number;
  at: number;
  lv: number;
  ch: number;
  ac: number;
  panel2: number;
  panel3: number;
  accent: number;
  fill: number;
  on: number;
  addBg: number;
  addInk: number;
  delBg: number;
  delInk: number;
}

const GRAPHITE: Rgb = {
  bg: 0x0d0e10,
  ink: 0xdee0e2,
  ink2: 0xb0b1b3,
  ink3: 0x8a8b8c,
  ink4: 0x68696b,
  ok: 0x57c98a,
  er: 0xe06c7a,
  at: 0xd9a441,
  lv: 0x3fb6c4,
  ch: 0x5e9cf5,
  ac: 0xc39afc,
  panel2: 0x1d1e20,
  panel3: 0x232427,
  accent: 0xa855f7,
  fill: 0xb082f7,
  on: 0x0d0d0f,
  addBg: 0,
  addInk: 0x7fd7a5,
  delBg: 0,
  delInk: 0xef8a95,
};

const PAPER: Rgb = {
  bg: 0xf2f2f2,
  ink: 0x3b3b3b,
  ink2: 0x515151,
  ink3: 0x6e6e6e,
  ink4: 0x8c8c8c,
  ok: 0x1e7d3e,
  er: 0xbf4240,
  at: 0x996100,
  lv: 0x00788b,
  ch: 0x1c6dc8,
  ac: 0x8d4dcc,
  panel2: 0xe8e8e8,
  panel3: 0xe4e4e4,
  accent: 0x752cb3,
  fill: 0x752cb3,
  on: 0xffffff,
  addBg: 0xdcebdf,
  addInk: 0x146b33,
  delBg: 0xf3dede,
  delInk: 0xa83234,
};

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
  return now % period < period / 2;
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
  ] as const) {
    if (has(cls, k)) fg = c;
  }
  if (has(cls, "it")) st.italic = true;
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
  if (has(cls, "inv")) {
    bg = p.ink;
    fg = p.bg;
  }
  if (has(cls, "blink") && !lit(now, 1000)) fg = mix(fg, p.bg, 0.25);
  // The caret blinks: this client has no terminal cursor to put there.
  if (has(cls, "cur") && lit(now, 1060)) bg = p.ink2;
  st.color = hex(fg);
  if (bg !== null) st.backgroundColor = hex(bg);
  return st;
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
  ] as const) {
    if (has(cls, k)) fg = c;
  }
  if (has(cls, "it")) st.italic = true;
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
  if (has(cls, "inv") || (has(cls, "cur") && lit(now, 1060))) st.inverse = true;
  if (has(cls, "blink") && !lit(now, 1000)) st.dimColor = true;
  if (fg !== undefined) st.color = fg;
  if (bg !== undefined) st.backgroundColor = bg;
  return st;
}

function mono(cls: string, now: number): Look {
  const st: Look = {};
  if (has(cls, "d") || has(cls, "dd")) st.dimColor = true;
  if (has(cls, "b")) st.bold = true;
  if (has(cls, "it")) st.italic = true;
  if (has(cls, "u") || has(cls, "hl2")) st.underline = true;
  if (has(cls, "st")) st.strikethrough = true;
  if (["sel", "inv", "btn", "hl", "sel2"].some((k) => has(cls, k)) || (has(cls, "cur") && lit(now, 1060))) {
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
          return on === "" ? s.text : `${on}${s.text}\x1b[0m`;
        })
        .join("")
        .replace(/\s+$/, ""),
    )
    .join("\n");
}

/** A row marker the screen puts where the banner's logo goes: `pixel:<state>:<row>`. */
export const PIXEL = "pixel:";

function cells(k: ThemeKind, cs: PixelCell[], key: number): ReactElement[] {
  return cs.map((c, j) => (
    <Text key={`${key}.${j}`} color={c.fg !== undefined ? hex(c.fg) : undefined} backgroundColor={c.bg !== undefined ? hex(c.bg) : undefined}>
      {k === "mono" ? " " : c.ch}
    </Text>
  ));
}

/** What a row marker at its head asks for: a theme preview. */
export const PREVIEW = "\u{E020}";

/**
 * One row: `line` cut to `w` cells and painted. A row whose first run is a
 * preview marker (`\u{E020}<theme>`, class `preview`) is painted in that theme.
 */
export function Row({ line, w, kind, now }: { line: Line; w: number; kind: ThemeKind; now: number }): ReactElement {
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
          const [, state, row] = s.cls.split(":");
          kids.push(...cells(k, markRow(state ?? "idle", now, Number(row), Array.from(s.text).length), i));
        } else if (s.text !== "") kids.push(<Text key={i} {...styleOf(k, s.cls, now)}>{s.text}</Text>);
        break;
      case "spin": {
        const f = SPIN[(Math.floor(now / 140) + spinAt) % SPIN.length]!;
        spinAt += 1;
        kids.push(<Text key={i} {...styleOf(k, s.cls, now)}>{f}</Text>);
        break;
      }
      case "px":
        // The 2-cell mark; mono never reaches here (the element says the word).
        kids.push(...cells(k, markTiny(s.state, now), i));
        break;
      case "blank":
        kids.push(<Text key={i}>{" ".repeat(s.w)}</Text>);
        break;
    }
  });
  return <Text wrap="truncate">{kids.length > 0 ? kids : " "}</Text>;
}
