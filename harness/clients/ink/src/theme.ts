/**
 * The small vocabulary of glyphs and colours every surface component shares.
 *
 * Kept in one file so two components cannot disagree about what `running`
 * looks like, and so a narrow terminal degrades in one place.
 */

import type { Status, TextStyle } from "@getorrery/protocol";
import { printable } from "@getorrery/cells";

import { GRAPHITE, type Palette } from "./palette.js";

/** Ink colour names. `undefined` means "the terminal's own foreground". */
export type Colour = string | undefined;

/** The meanings a surface colours: each is a design-system token in truecolor, a named colour below that. */
export type Role = "live" | "add" | "del" | "attn" | "change" | "muted" | "code" | "accent";

const NAMED: Record<Role, string | undefined> = {
  live: "cyan",
  add: "green",
  del: "red",
  attn: "yellow",
  change: "blue",
  muted: "gray",
  code: "cyan",
  accent: "magenta",
};

const TOKEN: Record<Role, keyof Palette> = {
  live: "stRunning",
  add: "stDone",
  del: "stBlocked",
  attn: "stWaiting",
  change: "vcsModified",
  muted: "stIdle",
  code: "ac",
  accent: "accent",
};

/**
 * Whether this terminal shows 24-bit colour: the same test as the ratatui
 * client's `detect_theme`, plus the stream's own colour depth. `NO_COLOR` and
 * `TERM=dumb` never; `ORRERY_THEME=ansi-16` forces the named colours.
 */
export function truecolor(
  env: NodeJS.ProcessEnv = process.env,
  depth: number | undefined = process.stdout?.getColorDepth?.(),
): boolean {
  if (env["NO_COLOR"] !== undefined || env["TERM"] === "dumb") return false;
  const theme = env["ORRERY_THEME"]?.toLowerCase();
  if (theme === "ansi-16" || theme === "ansi16") return false;
  if (env["COLORTERM"] === "truecolor" || env["COLORTERM"] === "24bit") return true;
  if (env["WT_SESSION"] || env["TERM_PROGRAM"] || process.platform === "win32") return true;
  return (depth ?? 0) >= 24;
}

/** The colour for a role: the Graphite token in truecolor, else the named colour. */
export function roleColour(role: Role, tc: boolean = truecolor()): string | undefined {
  return tc ? `#${GRAPHITE[TOKEN[role]].toString(16).padStart(6, "0")}` : NAMED[role];
}

/** How a status reads at a glance. */
export function statusGlyph(status: Status | null | undefined): string {
  switch (status) {
    case "pending":
      return "·";
    case "running":
      return "▸";
    case "done":
      return "✓";
    case "failed":
      return "✗";
    case "cancelled":
      return "⊘";
    default:
      return " ";
  }
}

/** The colour a status is drawn in. */
export function statusColour(status: Status | null | undefined): Colour {
  switch (status) {
    case "running":
      return roleColour("live");
    case "done":
      return roleColour("add");
    case "failed":
      return roleColour("del");
    case "cancelled":
      return roleColour("attn");
    default:
      return roleColour("muted");
  }
}

/** How a run of text is meant, as Ink props. */
export interface TextProps {
  color?: string;
  dimColor?: boolean;
  bold?: boolean;
  italic?: boolean;
}

/** `TextStyle` is a hint about meaning, never a colour; this is where it becomes one. */
export function styleProps(style: TextStyle | null | undefined): TextProps {
  switch (style) {
    case "muted":
      return { dimColor: true };
    case "emphasis":
      return { bold: true };
    case "code":
      return { color: roleColour("code") };
    case "error":
      return { color: roleColour("del") };
    case "success":
      return { color: roleColour("add") };
    case "warning":
      return { color: roleColour("attn") };
    default:
      return {};
  }
}

/** Cut a string to `width` columns, with an ellipsis when it did not fit. */
export function clip(raw: string, width: number): string {
  if (width <= 0) return "";
  const text = printable(raw);
  if (text.length <= width) return text;
  if (width === 1) return "…";
  return `${text.slice(0, width - 1)}…`;
}

/**
 * Extensions' status segments as one row (decision 0083 §3): `<ext> · <text>`,
 * two spaces apart, whole segments dropped from the right to fit `width`.
 */
export function extStatusRow(segs: readonly { ext: string; text: string }[], width: number): string {
  let out = "";
  for (const s of segs) {
    if (s.text === "") continue;
    const next = `${out}${out === "" ? "" : "  "}${s.ext} · ${printable(s.text)}`;
    if ([...next].length > width) break;
    out = next;
  }
  return out;
}

/**
 * Text from a model or an extension that may run over lines: each line
 * `printable`, so no control code reaches the terminal, line breaks kept.
 */
export function safe(text: string): string {
  return text.split("\n").map(printable).join("\n");
}

/** Pad to `width`, clipping first. Table columns and tree rows both want this. */
export function pad(text: string, width: number): string {
  return clip(text, width).padEnd(width, " ");
}
