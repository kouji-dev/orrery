// `@getorrery/app/ui` (decision 0158): Orrery's components, themed to the
// board's graphite palette, over nsh's. The shell imports this file as
// `./sdk/ui.js`; every JSX view gets it as `@getorrery/app/ui`; a Rust view's
// elements are drawn by these names (`ui/tree.tsx`). So one Button, one Row,
// one Tree everywhere, following the colour setting.
//
// Every nsh name stays exported; ours win where both name a thing (`Button`,
// `Tabs`, `Tab`, `Toggle`, `Tree`): a local export shadows an `export *`.
// Without colour (NO_COLOR) every tint is dropped, a button reads `[Label]`
// and a selection is bold: each component's shape reads without colour.
//
// Imports nothing but nsh: the same source runs in the shell, a view and a
// Rust view's block, which share no other module.
import * as nshAll from "nsh";
import { Canvas, cleanup, computed, effect, host, Image, keymap, Scroll, signal, Text, untracked, View } from "nsh";
import { fileIconDrawing, fileIconId } from "./file-icons.js";
import { clockText, keyText as keyTextOn } from "./text.js";
// Types only: the compiler drops the line, as in `app.ts`.
import type { Found, Mark as ThreadInfo, MarkBy, PicturePlace, Place } from "../../../app-sdk-ts/src/index";
export { clockText, cutMiddle } from "./text.js";
import { ContextMenu as NshContextMenu, DataTable, DiffView, Input, Menu as NshMenu, MenuItem as NshMenuItem, MenuSeparator as NshMenuSeparator, Submenu as NshSubmenu, TextView, Tree as NshTree } from "nsh/base";

export * from "nsh";
export * from "nsh/base";
// Both modules export `keymap` (nsh 0.6.1): named once, so it is not ambiguous.
export { keymap } from "nsh";

/** One cell is 8 × 16 points (nsh's terminal default). */
export const CW = 8;
export const CH = 16;

// nsh's terminal backend draws a faint tint as a gray step, losing its hue. So in a terminal a tint goes in
// as its hue (opaque: a bar over the body must cover it; nsh mixes a part of the hue into what is under), and
// the client's last pass (`tui::graphite`, which knows these hues) draws the board's tint in its place. A
// window draws the tint itself.
const inWindow = ((host as any).params ?? {}).window === true;
/**
 * The desktop client (plan 58): every component below draws the board's desktop form (`design/ade`), in points
 * and proportional type, instead of one row of cells. Set by the host (`params.desktop`), never by a view.
 */
export const desktop = ((host as any).params ?? {}).desktop === true;
/**
 * A text kept to `n` lines, cut with an ellipsis: spread it into the Text's `style`. nsh reads `numberOfLines`
 * from the style (as a prop it is ignored and the text wraps). Desktop only: a terminal row is cut by its cells.
 */
export const clamp = (n?: number) => (desktop && n ? { numberOfLines: n } : {});
/** On macOS the desktop shows a chord in its signs (`⌃⇧P`), elsewhere and in a terminal by name (`Ctrl+Shift+P`). */
const macKeys = desktop && String((nshAll as any).platform?.os ?? "") === "macos";
/** A key or a chord as every key hint shows it (`text.ts`), in the platform's signs on the desktop. */
export const keyText = (chord: string) => keyTextOn(chord, macKeys);
/** The desktop form's tokens (design/ds/orrery, theme graphite) that the cell form has no use for. */
export const ds = {
  // The desktop app registers the three at start (`harness/clients/desktop/src/fonts.rs`); the rest draw a glyph they lack.
  ui: 'Inter, "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif', // --font-ui
  mono: '"JetBrains Mono", "Cascadia Mono", Consolas, ui-monospace, monospace', // --font-mono
  brand: '"Space Grotesk", Inter, "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif', // --font-brand
  bg: "#121315", // --bg
  tabHover: "#1b1c1e", // a top-bar tab under the pointer: a step over --bg
  priHover: "#bd94fa", // a primary fill under the pointer
  erHover: "#e67f8b", // a danger fill under the pointer
  onRing: "#a855f773", // --accent at 45%: a chip that is on
  scrim: "#04050994", // --scrim: under a dialog, the palette, Go to and a view's dialog
  shadow: "0 8px 24px -10px #000000a6", // --shadow: menus, tooltips, dialogs
  // Kept for the views that read them: one scrim and one shadow now (board `#overlays`).
  scrimDim: "#04050994",
  scrimPane: "#04050994",
  shadowLg: "0 8px 24px -10px #000000a6",
  knob: "0 1px 3px #00000059", // --shadow-knob
  panel: "#17181a", // --panel
  well: "#0d0e10", // --well
  hair: "#353739", // --hair
  hair2: "#444548", // --hair-2
  hover: "#2b2c30", // a step over --panel-3, for a filled control under the pointer
  elev: "#2c2d30", // --elev: menus, tooltips
  elevHover: "#37393d", // --elev-hover
  ind: "#a855f7", // --accent: the selected tab's line, a focused field's border
  ring: "#a855f7", // --ui-ring: a solid 2-point accent ring, >= 3:1 on every ground (`focusRing`)
  onSolid: "#0d0d0f", // --on-solid: text on a danger fill, 6.1:1 on --sem-del
  checkLine: "#77787a", // --check-line: a checkbox's border, 4.0:1 on --panel
  checkFill: "#9d7fd8", // --check-fill: a checked box, a muted accent
  checkOn: "#0d0d0f", // --check-on: the mark on the fill, 6.0:1
  /** `--series-1` to `-4`: a chart's parts, in this order and never another. None means a state; a fifth is `palette.d`. */
  series: ["#a855f7", "#25b0b9", "#e07230", "#006c91"],
};
/** The keyboard focus ring (`--ui-ring`): a solid 2-point accent ring. Every control that takes focus draws it. */
export const focusRing = () => ({ boxShadow: `0 0 0 2px ${ds.ring}` });
/**
 * The board's type scale (`--fs-*` at scale 1, design/ds/orrery): every desktop font size is one of these (UX C13).
 * micro 10.5, tag 11 (a key chip, a count), badge 12, meta 13 (secondary text), body 14, then the headings.
 */
export const fs = { micro: 10.5, tag: 11, badge: 12, meta: 13, body: 14, sm: 16, md: 18, lg: 20, xl: 28 } as const;
/** The board's radii (`--r-*`): xs is a key chip's and a checkbox's 4, pill any round end (a badge, a chip, a dot). */
export const radius = { xs: 4, sm: 5, md: 8, lg: 12, xl: 15, pill: 999 } as const;
/** A view's toolbar, the row under its tabs (UX C19): one height for every view. `ViewBar` draws it. */
export const TOOLBAR_H = 36;
/** A row's box on the desktop: centred on its line, a fixed height. */
const line = (height: number) => ({ height, flexDirection: "row" as const, alignItems: "center" as const, flexShrink: 0 });
const tint = (hue: string, composed: string) => (inWindow ? composed : hue);
/** `.sel`'s hue for that pass: the accent's, set apart from a primary button's fill and from `bgAc`. */
const SEL_HUE = "#a070f0";

/**
 * The board's colours (design/ds/orrery tokens, theme graphite). `bg*` and
 * `sel` are the tokens' tints composed over `--term-bg` (`*P`: over `--panel-2`).
 */
export const palette = {
  term: "#0d0e10", // --term-bg: the body
  bar: "#1d1e20", // --panel-2: title bar, key bar, a panel, a block's header
  chip: "#232427", // --panel-3: chip, secondary button, kbd, field
  ink: "#dee0e2", // --ink
  d2: "#b0b1b3", // --ink-2
  d: "#8a8b8c", // --ink-3: muted
  // --ink-4: dim, rules, frames. In a terminal it goes in darker, so nsh reads it as its faint text on every
  // ground (as given it read as secondary text on the page); the last pass draws `--ink-4` there.
  dd: tint("#474849", "#68696b"),
  ac: "#c39afc", // --accent-ink
  pri: "#b082f7", // --accent-fill: primary's background
  onPri: "#0d0d0f", // --accent-on: primary's text
  lv: "#3fb6c4", // --sem-live
  ok: "#57c98a", // --sem-add
  at: "#d9a441", // --sem-attn
  er: "#e06c7a", // --sem-del
  ch: "#5e9cf5", // --sem-change
  sel: tint(SEL_HUE, "#20172c"),
  selP: tint(SEL_HUE, "#2e253a"),
  bgOk: tint("#57c98a", "#192c24"),
  bgAt: tint("#d9a441", "#322919"),
  bgEr: tint("#e06c7a", "#331f23"),
  bgLv: tint("#3fb6c4", "#162c30"),
  bgAc: tint("#c39afc", "#2c1c3e"),
  bgOkP: tint("#57c98a", "#263931"),
  bgAtP: tint("#d9a441", "#3f3626"),
  bgErP: tint("#e06c7a", "#402c30"),
};
export type Token = keyof typeof palette;

/**
 * The desktop's theme (`params.theme`): `dark` (graphite, the default), `light` (paper, design/ds/orrery's
 * `data-theme="paper"`) or `system` (the OS's, followed while it runs). A terminal keeps graphite.
 */
export type Look = "dark" | "light" | "system";
const DARK_DS = { ...ds };
const DARK = { ...palette };
// Paper's tokens; a tint is its colour at 12-20% over --term-bg, as graphite's are.
const LIGHT_DS: typeof ds = {
  ...ds,
  bg: "#dedede",
  tabHover: "#e8e8e8",
  priHover: "#8236c4",
  erHover: "#923231",
  onRing: "#8d4dcc73",
  scrim: "#1e1e1e57",
  shadow: "0 6px 18px -10px #00000047",
  scrimDim: "#1e1e1e57",
  scrimPane: "#1e1e1e57",
  shadowLg: "0 6px 18px -10px #00000047",
  panel: "#e8e8e8",
  well: "#e9e9e9",
  hair: "#d1d1d1",
  hair2: "#bababa",
  hover: "#dadada",
  elev: "#f7f7f7",
  elevHover: "#e9e9e9",
  ind: "#8d4dcc",
  ring: "#8d4dcc",
  onSolid: "#ffffff",
  checkLine: "#767676",
  checkFill: "#7d47b5",
  checkOn: "#ffffff",
  series: ["#8236c4", "#238daa", "#ad5b27", "#075388"],
};
const LIGHT: typeof palette = {
  term: "#f2f2f2",
  bar: "#f2f2f2",
  chip: "#e4e4e4",
  ink: "#3b3b3b",
  d2: "#515151",
  d: "#5d5d5d",
  dd: "#8c8c8c",
  ac: "#8d4dcc",
  pri: "#752cb3",
  onPri: "#ffffff",
  lv: "#006879",
  ok: "#1a6b35",
  at: "#855400",
  er: "#a63938",
  ch: "#185eac",
  sel: "#e6deee",
  selP: "#e2d8ec",
  bgOk: "#d4e2d9",
  bgAt: "#e6ded0",
  bgEr: "#ebd9d9",
  bgLv: "#d0e1e4",
  bgAc: "#e0d4eb",
  bgOkP: "#c8dbce",
  bgAtP: "#e0d5c2",
  bgErP: "#e8cfce",
};
/** Rises each time the desktop's tokens change: the shell draws itself again (`ds` and `palette` are read as it draws). */
export const look = signal(0);
let chosen: Look = "dark";
let shown = false; // light is shown
const osLight = () => (nshAll as any).colorScheme?.() === "light";
function paint() {
  const light = chosen === "system" ? osLight() : chosen === "light";
  if (light === shown) return;
  shown = light;
  Object.assign(ds, light ? LIGHT_DS : DARK_DS);
  Object.assign(palette, light ? LIGHT : DARK);
  Object.assign(windowText, { color: palette.ink, backgroundColor: ds.bg });
  look.update((n) => n + 1);
}
/** The look shown now: `light` or `dark` (`system` resolved). The shell tells the host, which tells the views. */
export const lookName = () => (look(), shown ? "light" : "dark");
/** Shows the desktop in `theme` (anything else is `dark`); nsh's own components follow. No-op in a terminal. */
export function setLook(theme?: string) {
  if (!desktop) return;
  chosen = theme === "light" || theme === "system" ? theme : "dark";
  (nshAll as any).setColorScheme?.(chosen);
  paint();
}

// In a window nothing sets the text's colour or font as a terminal does: the board's ink on its background, in
// a monospace font one cell wide and one cell tall, so the cell layout holds. A terminal keeps its own.
const font = ((host as any).params ?? {}).font as { family: string; size: number } | undefined;
/** The shell's root style, and every view's (`rooted`), in a window; nothing in a terminal. */
export const windowText = desktop
  ? { color: palette.ink, backgroundColor: ds.bg, fontFamily: ds.ui, fontSize: fs.body }
  : inWindow
  ? { color: palette.ink, backgroundColor: palette.term, ...(font ? { fontFamily: font.family, fontSize: font.size } : {}), lineHeight: CH }
  : {};
/** What the desktop app mounts for a view: the view itself in a terminal, the view in the window's text style in a window. */
// Held to its window (`flexBasis: 0`, `minHeight: 0`): sized by its content, a long view (Files of a big folder) ran
// past the window, and its list never scrolled.
export const rooted = (C: any) => (inWindow ? () => <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, ...windowText }}>{<C />}</View> : C);

if (desktop) {
  setLook(((host as any).params ?? {}).theme);
  // `system`: the OS's scheme is followed while Orrery runs.
  nshAll.effect(() => {
    osLight();
    if (chosen === "system") nshAll.untracked(paint);
  });
}

// The shell is started with `params.mono`; a view hears the app's `theme.colour`.
const params = ((host as any).params ?? {}) as { mono?: unknown };
const inShell = typeof params.mono === "boolean";
const colourOn = signal(inShell ? params.mono !== true : true);
if (!inShell) {
  const read = (s: any) => colourOn.set(s?.theme?.colour !== false);
  host.on("app.state", read);
  // A Rust view's block may not make this call; it hears `app.state` all the same.
  host.call("orrery.app", { op: "state" }).then(read, () => {});
}

/** Colour is on (no NO_COLOR): reactive in a view, fixed in the shell. */
export function colour(): boolean {
  return colourOn();
}
/** A token's colour, or `undefined` without colour. */
export function tone(t: Token | undefined): string | undefined {
  return t && colourOn() ? palette[t] : undefined;
}

type Kids = { children?: any };
const row = { height: CH, flexDirection: "row" as const };
/** A component's words: `text`, or its text child (a Rust view sends the label as the element's text). */
const textOf = (p: { text?: string; children?: any }) => {
  const c = typeof p.children === "function" ? p.children() : p.children;
  return p.text ?? (Array.isArray(c) ? c.join("") : String(c ?? ""));
};

/** Muted (`--ink-3`) and dim (`--ink-4`) text. */
export function Muted(p: Kids & { style?: any; numberOfLines?: number }) {
  return <Text style={{ ...clamp(p.numberOfLines), color: tone("d"), ...(p.style ?? {}) }}>{p.children}</Text>;
}
export function Dim(p: Kids & { style?: any; numberOfLines?: number }) {
  return <Text style={{ ...clamp(p.numberOfLines), color: tone("dd"), ...(p.style ?? {}) }}>{p.children}</Text>;
}

export type ButtonKind = "primary" | "secondary" | "danger" | "ghost";
export type ButtonSize = "sm" | "md" | "lg";
const BTN: Record<ButtonSize, { h: number; px: number; fs: number; gap: number; icon: number }> = {
  sm: { h: 22, px: 8, fs: 12, gap: 4, icon: 12 },
  md: { h: 28, px: 10, fs: 14, gap: 7, icon: 13 },
  lg: { h: 34, px: 16, fs: 16, gap: 7, icon: 15 },
};
/** The pointer is over it: a signal and the two handlers that keep it. */
function hovering() {
  const on = signal(false);
  return { on, enter: () => on.set(true), leave: () => on.set(false) };
}
/**
 * A button as the board draws it (`.o-btn`); `[Label]` without colour. Its label is `text`, or its text child;
 * `icon` (a name in `ICONS`) leads it; `size` is the desktop's height (sm 22, md 28, lg 34 points).
 */
export function Button(p: Kids & { text?: string; kind?: ButtonKind; icon?: IconName | string; size?: ButtonSize; disabled?: boolean; onPress?: () => void }) {
  const k = () => p.kind ?? "secondary";
  const bg = () => (p.disabled ? tone("chip") : k() === "primary" ? tone("pri") : k() === "danger" ? tone("er") : k() === "ghost" ? undefined : tone("chip"));
  const fg = () => (p.disabled ? tone("dd") : k() === "primary" ? tone("onPri") : k() === "danger" ? tone("term") : k() === "ghost" ? tone("ac") : tone("ink"));
  if (desktop) {
    const h = hovering();
    const sz = () => BTN[p.size ?? "md"] ?? BTN.md;
    const solid = () => k() === "primary" || k() === "danger";
    // .o-btn: primary and danger filled; secondary an outline (`.btn.ghost-hair`); ghost quiet until hovered.
    const fill = () => (k() === "primary" ? (h.on() && !p.disabled ? ds.priHover : palette.pri) : k() === "danger" ? (h.on() ? ds.erHover : palette.er) : k() === "ghost" && h.on() ? palette.chip : "transparent");
    const ink = () => (k() === "primary" ? palette.onPri : k() === "danger" ? ds.onSolid : h.on() ? palette.ink : palette.d2);
    const label = () => textOf(p);
    return (
      <View
        onPress={() => (p.disabled ? undefined : p.onPress?.())}
        onMouseEnter={h.enter}
        onMouseLeave={h.leave}
        focusVisibleStyle={focusRing()}
        style={{
          ...line(sz().h),
          justifyContent: "center",
          gap: sz().gap,
          paddingHorizontal: label() ? sz().px : 0,
          width: label() ? undefined : sz().h,
          borderRadius: radius.sm,
          borderWidth: 1,
          borderColor: k() === "secondary" ? (h.on() && !p.disabled ? ds.hair2 : ds.hair) : "transparent",
          // Disabled: the whole button at 40% (`.o-btn:disabled`), a primary keeps its fill.
          backgroundColor: fill(),
          opacity: p.disabled ? 0.4 : 1,
          cursor: p.disabled ? "default" : "pointer",
        }}
      >
        {p.icon ? <Icon name={p.icon} size={sz().icon} color={ink()} /> : null}
        {label() ? <Text style={{ ...clamp(1), fontSize: sz().fs, color: ink(), fontWeight: solid() ? "600" : "400" }}>{label()}</Text> : null}
      </View>
    );
  }
  const glyph = () => (p.icon ? `${(ICONS as Record<string, string>)[p.icon] ?? p.icon} ` : "");
  return (
    <Text
      onPress={() => (p.disabled ? undefined : p.onPress?.())}
      style={{ backgroundColor: bg(), color: fg(), fontWeight: k() === "primary" || k() === "danger" ? "700" : "400" }}
    >
      {colourOn() ? ` ${glyph()}${textOf(p)} ` : `[${glyph()}${textOf(p)}]`}
    </Text>
  );
}

/** A tooltip in the kit's look for any view's `tooltip` (a plain string there draws the system's): nothing for no text. */
export const tip = (text?: string | null) => (text ? tipBody(text) : undefined);
/** The tooltip's box (`.o-tip`): small text on the raised surface. */
const tipBody = (text: string) => (
  <View style={{ maxWidth: 280, paddingVertical: 4, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
    <Text style={{ fontFamily: ds.ui, fontSize: fs.badge, color: palette.ink }}>{text}</Text>
  </View>
);

export type IconButtonSize = "sm" | "md" | "lg";
const ICON_BTN: Record<IconButtonSize, { box: number; icon: number }> = { sm: { box: 24, icon: 12 }, md: { box: 28, icon: 14 }, lg: { box: 34, icon: 16 } };
/** An icon button's box and icon: a size in points (an older caller's) snaps to the nearest of the three. */
export const iconButtonSize = (s?: IconButtonSize | number) =>
  ICON_BTN[typeof s === "number" ? (s <= 25 ? "sm" : s <= 31 ? "md" : "lg") : (s ?? "md")] ?? ICON_BTN.md;
/**
 * A one-icon button (`.o-btn--icon`): `icon` is a name in `ICONS` (drawn as a vector on the desktop) or any one
 * glyph (`⋯`). `title` is its tooltip on the desktop; `active` draws it pressed (a toggle that is on). `Close` is its ✕.
 * `size` is one of three (UX C18): sm 24 (the smallest press target, C9), md 28 (`--ctl-h`, the default), lg 34.
 * `testID` is what a test finds it by; `dim` fades it (an inactive tab's ✕) until the pointer or the keys reach it;
 * `drop` draws a drop's 2-point line on its left. `busy`: its work runs: a still ring in place of the icon, and a
 * press does nothing (a second Refresh while one reads).
 */
export function IconButton(p: { icon: string; tone?: Token; title?: string; label?: string; active?: boolean; size?: IconButtonSize | number; kind?: "primary" | "danger"; onPress?: (e?: any) => void; testID?: string; dim?: boolean; drop?: boolean; busy?: boolean }) {
  if (desktop) {
    const h = hovering();
    const sz = () => iconButtonSize(p.size);
    const box = () => sz().box;
    // `.o-btn--icon` filled: primary (Start) and danger (Stop), as `Button`'s fills.
    const fill = () => (p.kind === "primary" ? (h.on() ? ds.priHover : palette.pri) : p.kind === "danger" ? (h.on() ? ds.erHover : palette.er) : null);
    const ink = () => (p.kind === "primary" ? palette.onPri : p.kind === "danger" ? ds.onSolid : p.active ? palette.ac : h.on() ? palette.ink : (tone(p.tone ?? "d") ?? palette.d));
    return (
      <View
        onPress={p.busy ? undefined : p.onPress}
        onMouseEnter={h.enter}
        onMouseLeave={h.leave}
        tooltip={p.title ? tipBody(p.title) : undefined}
        accessibilityState={p.busy ? { busy: true, disabled: true } : undefined}
        // What a screen reader says (and a test finds): an icon has no words.
        accessibilityLabel={p.label}
        testID={p.testID}
        focusVisibleStyle={p.dim ? { ...focusRing(), opacity: 1 } : focusRing()}
        style={{
          ...line(box()),
          width: box(),
          justifyContent: "center",
          borderRadius: radius.sm,
          borderWidth: 1,
          borderColor: p.active ? ds.hair2 : "transparent",
          ...(p.drop ? { borderLeftWidth: 2, borderLeftColor: ds.ind } : null),
          backgroundColor: fill() ?? (p.active || h.on() ? palette.chip : "transparent"),
          opacity: (p.dim && !h.on()) || p.busy ? 0.45 : 1,
          cursor: p.busy ? "default" : "pointer",
        }}
      >
        {p.busy ? <Ring size={sz().icon} color={ink()} /> : <Icon name={p.icon} size={sz().icon} color={ink()} />}
      </View>
    );
  }
  return (
    <Text onPress={p.busy ? undefined : p.onPress} style={{ color: tone(p.tone ?? "d") }}>
      {p.busy ? "… " : `${p.icon} `}
    </Text>
  );
}

/** A ring with one side open: work running. Still (no timer runs for it): a view draws it while it waits. */
export function Ring(p: { size?: number; color?: string }) {
  const z = p.size ?? 12;
  return <View style={{ width: z, height: z, borderRadius: z / 2, borderWidth: 1.5, borderColor: p.color ?? palette.d, borderRightColor: "transparent", flexShrink: 0 }} />;
}

/** A count as a badge reads it: over 99 is "99+". */
export const countText = (n: number): string => (n > 99 ? "99+" : String(n));
export function Close(p: { onPress?: () => void; dim?: boolean }) {
  return <IconButton icon={desktop ? "close" : "✕"} tone={p.dim ? "dd" : "d"} onPress={p.onPress} title={desktop ? "Close" : undefined} />;
}

/** The icons a view may name. The terminal draws each as one character; the desktop as a vector (`ICON_PATHS`). */
export const ICONS = {
  plus: "+", close: "✕", check: "✓", search: "⌕", settings: "⚙", reload: "↻", play: "▶", stop: "■", pause: "⏸",
  "chevron-right": "▸", "chevron-down": "▾", "chevron-left": "◂", "chevron-up": "▴", folder: "▸", file: "·",
  branch: "⎇", commit: "◉", diff: "±", terminal: "❯", agent: "✳", bell: "◔", feedback: "✎", extensions: "⧉",
  machines: "▤", sidebar: "◧", panel: "▭", split: "◫", trash: "✗", edit: "✎", more: "…", warning: "▲", info: "ℹ",
  sun: "☼", moon: "☾", pin: "⌖", link: "↗", copy: "⧉", history: "↺", send: "➤", attach: "⌇", cloud: "☁",
  x: "✕", minus: "−", "folder-open": "▾", "git-pull-request": "⇅", pr: "⇅", merge: "⤙", stage: "↓", discard: "↺",
  push: "↑", pull: "↓", "arrow-left": "←", "arrow-right": "→", "arrow-up": "↑", "arrow-down": "↓", enter: "↵",
  eye: "◉", "eye-off": "◌", minimize: "▁", maximize: "□", restore: "❐", layers: "≡", grid: "▦", columns: "▥",
  "split-row": "⊟", "panel-left": "◧", "panel-right": "◨", "more-vertical": "⋮", chat: "✉", git: "⎇",
  clock: "◷", bolt: "ϟ", zap: "ϟ", flag: "⚑", spark: "✦", box: "▣", globe: "◍", server: "▤", database: "◫",
  rocket: "↗", archive: "▤", rename: "✎", external: "↗", tag: "#", timeline: "≡", graph: "⑂", cpu: "▣",
  refresh: "↻", user: "◯", bot: "✳", key: "⚷", lock: "▣", download: "↓", upload: "↑", filter: "⧩", menu: "≡",
  help: "?", "check-circle": "✓", "x-circle": "✗", alert: "▲", home: "⌂", relay: "⇄", phone: "▯", grip: "⋮",
  repo: "▤", monitor: "▭", puzzle: "⧉", square: "□", circle: "○", dot: "●",
} as const;
export type IconName = keyof typeof ICONS;

// The board's icon set (design/ade/ade-components.dc.html "Icons": a 24 grid, 1.7 stroke, round caps), and the
// design system's (design/ds/orrery `ds-icon`) for the names the board has none of; circles and rects as paths.
const KIT: Record<string, string> = {
  agent: "M12 3l7 4v5c0 4.4-3 7.6-7 9-4-1.4-7-4.6-7-9V7l7-4z",
  branch: "M6 4v9M6 13a3 3 0 003 3h3a3 3 0 003-3V9M6 4a2 2 0 100-.01M15 9a2 2 0 100-.01M9 19a2 2 0 100-.01",
  terminal: "M5 6l5 4-5 4M12 16h7",
  diff: "M9 4v12M9 8H4m5 4H4M15 20V8m0 8h5m-5-4h5",
  chat: "M4 5h16v10H9l-4 4V5z",
  git: "M4 12h6m4 0h6M10 12a2 2 0 104 0 2 2 0 00-4 0z",
  commit: "M4 12h5m6 0h5M12 9a3 3 0 100 6 3 3 0 000-6z",
  bell: "M6 9a6 6 0 1112 0c0 5 2 6 2 6H4s2-1 2-6zM10 20a2 2 0 004 0",
  play: "M7 5l11 7-11 7V5z",
  pause: "M8 5v14M16 5v14",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
  check: "M5 12l5 5L20 6",
  x: "M6 6l12 12M18 6L6 18",
  "chevron-right": "M9 6l6 6-6 6",
  "chevron-down": "M6 9l6 6 6-6",
  "chevron-left": "M15 6l-6 6 6 6",
  "chevron-up": "M6 15l6-6 6 6",
  folder: "M4 7a2 2 0 012-2h4l2 2h6a2 2 0 012 2v8a2 2 0 01-2 2H6a2 2 0 01-2-2V7z",
  "folder-open": "M4 7a2 2 0 012-2h4l2 2h6a2 2 0 012 2H4V7zM3 9h18l-2 9a1 1 0 01-1 .8H6a1 1 0 01-1-.8L3 9z",
  file: "M7 3h7l5 5v13H7V3z M14 3v5h5",
  clock: "M12 7v5l4 2M12 3a9 9 0 100 18 9 9 0 000-18z",
  bolt: "M13 3L5 14h6l-1 7 8-11h-6l1-7z",
  search: "M11 4a7 7 0 105 12l4 4M11 4a7 7 0 010 14",
  sun: "M12 4V2m0 20v-2m8-8h2M2 12h2m13.7-5.7l1.4-1.4M4.9 19.1l1.4-1.4m0-11.4L4.9 4.9m14.2 14.2l-1.4-1.4M12 8a4 4 0 100 8 4 4 0 000-8z",
  moon: "M20 13A8 8 0 119 3a6 6 0 0011 10z",
  merge: "M7 4v8a4 4 0 004 4h6M7 4a2 2 0 100-.01M17 16a2 2 0 100 .01M7 12a2 2 0 100 .01",
  layers: "M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5",
  grid: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  columns: "M4 4h4v16H4zM10 4h4v16h-4zM16 4h4v16h-4z",
  timeline: "M4 7h16M4 12h10M4 17h13M19 10v4",
  graph: "M6 6a2 2 0 100-.01M18 6a2 2 0 100-.01M12 18a2 2 0 100-.01M7.5 7.5l3 8M16.5 7.5l-3 8",
  more: "M5 12a1 1 0 100-.01M12 12a1 1 0 100-.01M19 12a1 1 0 100-.01",
  "more-vertical": "M12 5a1 1 0 100-.01M12 12a1 1 0 100-.01M12 19a1 1 0 100-.01",
  stop: "M7 7h10v10H7z",
  refresh: "M4 11a8 8 0 0114-5l2 2M20 13a8 8 0 01-14 5l-2-2M18 4v4h-4M6 20v-4h4",
  cpu: "M9 3v2m6-2v2M9 19v2m6-2v2M3 9h2m-2 6h2m14-6h2m-2 6h2M7 7h10v10H7z",
  link: "M9 15l6-6M10 7l1-1a4 4 0 016 6l-1 1M14 17l-1 1a4 4 0 01-6-6l1-1",
  flag: "M5 21V4m0 0h11l-2 4 2 4H5",
  spark: "M12 3v4m0 10v4m9-9h-4M7 12H3m12.5-5.5l-2 2m-5 5l-2 2m9 0l-2-2m-5-5l-2-2",
  box: "M3.3 7.5L12 3l8.7 4.5v9L12 21l-8.7-4.5v-9zM3.3 7.5L12 12m0 0l8.7-4.5M12 12v9",
  globe: "M12 3a9 9 0 100 18 9 9 0 000-18zM3 12h18M12 3c2.5 2.5 3.5 6 3.5 9S14.5 18.5 12 21M12 3c-2.5 2.5-3.5 6-3.5 9S9.5 18.5 12 21",
  server: "M4 5h16v5H4zM4 14h16v5H4zM7.5 7.5h.01M7.5 16.5h.01",
  database: "M12 5c4.4 0 8 1.1 8 2.5S16.4 10 12 10 4 8.9 4 7.5 7.6 5 12 5zM4 7.5v9c0 1.4 3.6 2.5 8 2.5s8-1.1 8-2.5v-9M4 12c0 1.4 3.6 2.5 8 2.5s8-1.1 8-2.5",
  rocket: "M5 15c-1 1-1.5 4-1.5 4s3-.5 4-1.5M9 11a8 8 0 015-7c3 0 4 1 4 4a8 8 0 01-7 5l-2.5.5L8.5 14 9 11zM14.5 9.5h.01",
  archive: "M4 7h16v3H4zM5 10v9h14v-9M10 14h4",
  trash: "M5 7h14M9 7V5h6v2m-8 0v12h10V7M10 11v5m4-5v5",
  rename: "M4 20h16M4 16l9-9 3 3-9 9H4v-3zM13 7l3 3",
  copy: "M9 9h10v10H9zM5 15V5h10",
  external: "M14 5h5v5M19 5l-7 7M11 5H6a1 1 0 00-1 1v12a1 1 0 001 1h12a1 1 0 001-1v-5",
  push: "M12 19V7m0 0l-5 5m5-5l5 5M5 4h14",
  pr: "M7 5v10m0 4a2 2 0 100 .01M7 5a2 2 0 100 .01M17 9v6m0 4a2 2 0 100 .01M17 9a2 2 0 100-4h-3l2-2m0 4l-2-2",
  stage: "M12 4v10m0 0l4-4m-4 4l-4-4M5 18h14",
  discard: "M4 11a8 8 0 0114-5l2 2M6 20l-2-2 2-2M20 13a8 8 0 01-14 5",
  enter: "M9 10l-4 4 4 4M5 14h11a4 4 0 004-4V5",
  split: "M4 5h16v14H4zM12 5v14",
  "split-row": "M4 5h16v14H4zM4 12h16",
  "panel-left": "M4 5h16v14H4zM9.5 5v14",
  "panel-right": "M4 5h16v14H4zM14.5 5v14",
  panel: "M4 5h16v14H4zM4 14.5h16",
  tag: "M11 3H3v8l9.5 9.5a1.8 1.8 0 002.5 0l6-6a1.8 1.8 0 000-2.5L11 3zM6.5 6.5h.01",
  settings:
    "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2zM9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0",
  info: "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M12 16v-4M12 8h.01",
  alert: "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3M12 9v4M12 17h.01",
  history: "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5M12 7v5l4 2",
  send: "m22 2-7 20-4-9-9-4ZM22 2 11 13",
  attach: "m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48",
  cloud: "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z",
  eye: "M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0",
  "eye-off":
    "M10.73 5.08a10.74 10.74 0 0 1 11.2 6.57 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-1.44 2.49M14.08 14.16a3 3 0 0 1-4.24-4.24M17.48 17.5a10.75 10.75 0 0 1-15.42-5.15 1 1 0 0 1 0-.7 10.75 10.75 0 0 1 4.45-5.14M2 2l20 20",
  minimize: "M8 3v3a2 2 0 0 1-2 2H3M21 8h-3a2 2 0 0 1-2-2V3M3 16h3a2 2 0 0 1 2 2v3M16 21v-3a2 2 0 0 1 2-2h3",
  maximize: "M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3",
  restore: "M8 8h12v12H8zM4 16V4h12",
  "arrow-up": "m5 12 7-7 7 7M12 19V5",
  "arrow-down": "M12 5v14M0 0m19 12-7 7-7-7",
  "arrow-left": "m12 19-7-7 7-7M19 12H5",
  "arrow-right": "M5 12h14M0 0m12 5 7 7-7 7",
  puzzle:
    "M15.39 4.39a1 1 0 0 0 1.68-.47 2.5 2.5 0 1 1 3.01 3.01 1 1 0 0 0-.47 1.68l1.68 1.68a2.4 2.4 0 0 1 0 3.42l-1.61 1.61a1 1 0 0 1-1.68-.47 2.5 2.5 0 1 0-3.01 3.01 1 1 0 0 1 .47 1.68l-1.61 1.61a2.4 2.4 0 0 1-3.42 0l-1.68-1.68a1 1 0 0 0-1.68.47 2.5 2.5 0 1 1-3.01-3.01 1 1 0 0 0 .47-1.68l-1.68-1.68a2.4 2.4 0 0 1 0-3.42l1.61-1.61a1 1 0 0 1 1.68.47 2.5 2.5 0 1 0 3.01-3.01 1 1 0 0 1-.47-1.68l1.61-1.61a2.4 2.4 0 0 1 3.42 0z",
  monitor: "M4.5 5h15a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1 -1.5 1.5h-15a1.5 1.5 0 0 1 -1.5 -1.5v-8a1.5 1.5 0 0 1 1.5 -1.5zM8 20h8M12 16v4",
  edit: "M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z",
  pin: "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z",
  user: "M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2M8 7a4 4 0 1 0 8 0a4 4 0 1 0 -8 0",
  bot: "M12 8V4H8M6 8h12a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-12a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2zM2 14h2M20 14h2M15 13v2M9 13v2",
  key: "M2 15.5a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0 -11 0M0 0m21 2-9.6 9.6M0 0m15.5 7.5 3 3L22 7l-3-3",
  lock: "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2zM7 11V7a5 5 0 0 1 10 0v4",
  download: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M0 0m7 10 5 5 5-5M12 15V3",
  upload: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M0 0m17 8-5-5-5 5M12 3v12",
  filter: "M22 3H2l8 9.46V19l4 2v-8.54z",
  menu: "M4 6h16M4 12h16M4 18h16",
  help: "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3M12 17h.01",
  "check-circle": "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M0 0m9 12 2 2 4-4",
  "x-circle": "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M0 0m15 9-6 6M0 0m9 9 6 6",
  home: "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8M3 10a2 2 0 0 1 .71-1.53l7-6a2 2 0 0 1 2.58 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  zap: "M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z",
  relay: "M4.9 16.1C1 12.2 1 5.8 4.9 1.9M7.8 4.7a6.14 6.14 0 0 0-.8 7.5M10 9a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M16.2 4.8c2 2 2.26 5.11.8 7.47M19.1 1.9a9.96 9.96 0 0 1 0 14.1M9.5 18h5M0 0m8 22 4-11 4 11",
  phone: "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-16a2 2 0 0 1 2 -2zM12 18h.01",
  grip: "M9 12a1 1 0 100-.01M9 5a1 1 0 100-.01M9 19a1 1 0 100-.01M15 12a1 1 0 100-.01M15 5a1 1 0 100-.01M15 19a1 1 0 100-.01",
  repo: "M6 3h11a1 1 0 0 1 1 1v16l-3-2-3 2-3-2-3 2V4a1 1 0 0 1 1-1zM9 7h6",
  square: "M5 3h14a2 2 0 012 2v14a2 2 0 01-2 2H5a2 2 0 01-2-2V5a2 2 0 012-2z",
  circle: "M12 3a9 9 0 100 18 9 9 0 000-18z",
  dot: "M12 11a1 1 0 100 2 1 1 0 000-2z",
};
// The desktop app's names for the board's drawings.
const ALIAS: Record<string, string> = {
  close: "x", reload: "refresh", feedback: "chat", extensions: "puzzle", machines: "server", sidebar: "panel-left",
  warning: "alert", "git-pull-request": "pr", pull: "stage",
};
/** The vector drawing of an icon name (a 24-unit SVG path), if the desktop has one. */
export const ICON_PATHS: Record<string, string> = { ...KIT, ...Object.fromEntries(Object.entries(ALIAS).map(([k, v]) => [k, KIT[v]])) };
// nsh's Path2D (parsed natively once per name; the loose nsh types do not declare it).
const Path2D = (nshAll as any).Path2D as new (d: string) => unknown;
const parsed = new Map<string, unknown>();
const path2d = (name: string, d = ICON_PATHS[name]) => {
  let p = parsed.get(name);
  if (!p) parsed.set(name, (p = new Path2D(d)));
  return p;
};

/**
 * The agents' own marks, by launcher id (what `launchers` answers): the @lobehub/icons set the landing uses
 * (`landing/brand/agent-*.svg`, MIT), mono, a 24-unit grid, filled even-odd. Orrery's is the `Logo`.
 */
export const BRAND_PATHS: Record<string, string> = {
  claude: "M20.998 10.949H24v3.102h-3v3.028h-1.487V20H18v-2.921h-1.487V20H15v-2.921H9V20H7.488v-2.921H6V20H4.487v-2.921H3V14.05H0V10.95h3V5h17.998v5.949zM6 10.949h1.488V8.102H6v2.847zm10.51 0H18V8.102h-1.49v2.847z",
  codex: "M8.086.457a6.105 6.105 0 013.046-.415c1.333.153 2.521.72 3.564 1.7a.117.117 0 00.107.029c1.408-.346 2.762-.224 4.061.366l.063.03.154.076c1.357.703 2.33 1.77 2.918 3.198.278.679.418 1.388.421 2.126a5.655 5.655 0 01-.18 1.631.167.167 0 00.04.155 5.982 5.982 0 011.578 2.891c.385 1.901-.01 3.615-1.183 5.14l-.182.22a6.063 6.063 0 01-2.934 1.851.162.162 0 00-.108.102c-.255.736-.511 1.364-.987 1.992-1.199 1.582-2.962 2.462-4.948 2.451-1.583-.008-2.986-.587-4.21-1.736a.145.145 0 00-.14-.032c-.518.167-1.04.191-1.604.185a5.924 5.924 0 01-2.595-.622 6.058 6.058 0 01-2.146-1.781c-.203-.269-.404-.522-.551-.821a7.74 7.74 0 01-.495-1.283 6.11 6.11 0 01-.017-3.064.166.166 0 00.008-.074.115.115 0 00-.037-.064 5.958 5.958 0 01-1.38-2.202 5.196 5.196 0 01-.333-1.589 6.915 6.915 0 01.188-2.132c.45-1.484 1.309-2.648 2.577-3.493.282-.188.55-.334.802-.438.286-.12.573-.22.861-.304a.129.129 0 00.087-.087A6.016 6.016 0 015.635 2.31C6.315 1.464 7.132.846 8.086.457zm-.804 7.85a.848.848 0 00-1.473.842l1.694 2.965-1.688 2.848a.849.849 0 001.46.864l1.94-3.272a.849.849 0 00.007-.854l-1.94-3.393zm5.446 6.24a.849.849 0 000 1.695h4.848a.849.849 0 000-1.696h-4.848z",
  cursor: "M22.106 5.68L12.5.135a.998.998 0 00-.998 0L1.893 5.68a.84.84 0 00-.419.726v11.186c0 .3.16.577.42.727l9.607 5.547a.999.999 0 00.998 0l9.608-5.547a.84.84 0 00.42-.727V6.407a.84.84 0 00-.42-.726zm-.603 1.176L12.228 22.92c-.063.108-.228.064-.228-.061V12.34a.59.59 0 00-.295-.51l-9.11-5.26c-.107-.062-.063-.228.062-.228h18.55c.264 0 .428.286.296.514z",
  copilot: "M19.245 5.364c1.322 1.36 1.877 3.216 2.11 5.817.622 0 1.2.135 1.592.654l.73.964c.21.278.323.61.323.955v2.62c0 .339-.173.669-.453.868C20.239 19.602 16.157 21.5 12 21.5c-4.6 0-9.205-2.583-11.547-4.258-.28-.2-.452-.53-.453-.868v-2.62c0-.345.113-.679.321-.956l.73-.963c.392-.517.974-.654 1.593-.654l.029-.297c.25-2.446.81-4.213 2.082-5.52 2.461-2.54 5.71-2.851 7.146-2.864h.198c1.436.013 4.685.323 7.146 2.864zm-7.244 4.328c-.284 0-.613.016-.962.05-.123.447-.305.85-.57 1.108-1.05 1.023-2.316 1.18-2.994 1.18-.638 0-1.306-.13-1.851-.464-.516.165-1.012.403-1.044.996a65.882 65.882 0 00-.063 2.884l-.002.48c-.002.563-.005 1.126-.013 1.69.002.326.204.63.51.765 2.482 1.102 4.83 1.657 6.99 1.657 2.156 0 4.504-.555 6.985-1.657a.854.854 0 00.51-.766c.03-1.682.006-3.372-.076-5.053-.031-.596-.528-.83-1.046-.996-.546.333-1.212.464-1.85.464-.677 0-1.942-.157-2.993-1.18-.266-.258-.447-.661-.57-1.108-.32-.032-.64-.049-.96-.05zm-2.525 4.013c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zm5 0c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zM7.635 5.087c-1.05.102-1.935.438-2.385.906-.975 1.037-.765 3.668-.21 4.224.405.394 1.17.657 1.995.657h.09c.649-.013 1.785-.176 2.73-1.11.435-.41.705-1.433.675-2.47-.03-.834-.27-1.52-.63-1.813-.39-.336-1.275-.482-2.265-.394zm6.465.394c-.36.292-.6.98-.63 1.813-.03 1.037.24 2.06.675 2.47.968.957 2.136 1.104 2.776 1.11h.044c.825 0 1.59-.263 1.995-.657.555-.556.765-3.187-.21-4.224-.45-.468-1.335-.804-2.385-.906-.99-.088-1.875.058-2.265.394zM12 7.615c-.24 0-.525.015-.84.044.03.16.045.336.06.526l-.001.159a2.94 2.94 0 01-.014.25c.225-.022.425-.027.612-.028h.366c.187 0 .387.006.612.028-.015-.146-.015-.277-.015-.409.015-.19.03-.365.06-.526a9.29 9.29 0 00-.84-.044z",
  gemini: "M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z",
  pi: "M1 1h16.5v11H12v5.5H6.5V23H1V1zm5.5 5.5V12H12V6.5H6.5zM17.5 12H23v11h-5.5V12z",
  opencode: "M16 6H8v12h8V6zm4 16H4V2h16v20z",
};
/** A mark drawn in its brand's own colour (Claude Code's, as `landing/brand/agent-claude-code.svg`); the others take the ink. */
const BRAND_INK: Record<string, string> = { claude: "#D97757" };

/**
 * The Monogram (`<ds-logo>`, static, `design/design-system/components/bundle.js` `OrrLogo.monogram`) on its 200-unit
 * grid: the band (a ring r 56, 32 wide) less the gap around the planet (r 26 at 56, -45°) as one outline, the planet
 * (r 16) white on dark and ink on light, the band in the brand gradient (its axis turned -45° with the band).
 */
const MONOGRAM = {
  band: "M164.476 67.956A72 72 0 1 1 132.044 35.524A26 26 0 0 0 113.676 62.41A40 40 0 1 0 137.59 86.324A26 26 0 0 0 164.476 67.956Z",
  planet: "M155.598 60.402A16 16 0 1 1 123.598 60.402A16 16 0 1 1 155.598 60.402Z",
  stops: [[0, "#ff5d9e"], [0.55, "#a855f7"], [1, "#6d6af8"]] as [number, string][],
};

/** Orrery's mark, the Monogram, exactly as the design draws it, `size` points square (24). A terminal draws `◉`. */
export function Logo(p: { size?: number; wordmark?: number }) {
  if (!desktop) return <Text style={{ color: tone("ac") }}>◉</Text>;
  // The wordmark (`<ds-logo wordmark>`): the mark stands in for the O of "orrery", 0.6 em square on the baseline,
  // then "rrery" at `wordmark` points.
  if (p.wordmark) {
    const f = p.wordmark;
    return (
      <View accessibilityLabel="Orrery" style={{ flexDirection: "row", alignItems: "flex-end", flexShrink: 0 }}>
        {/* The ring (0.72 of the Logo's box) is 0.584 em, as the design's 0.6 em box drawn from (26,26) to (174,174);
            its bottom 0.027 em under the baseline, which sits Space Grotesk's descent (0.292 em) over the line's foot. */}
        <View style={{ marginLeft: f * -0.0755, marginRight: f * -0.0705, marginBottom: f * 0.1515 }}>
          <Logo size={f * 0.811} />
        </View>
        <Text style={{ fontFamily: ds.brand, fontSize: f, fontWeight: "600", letterSpacing: -0.3, color: palette.ink }}>rrery</Text>
      </View>
    );
  }
  const s = () => p.size ?? 24;
  return (
    <View accessibilityLabel="Orrery" style={{ width: s(), height: s(), flexShrink: 0 }}>
      <Canvas
        style={{ width: s(), height: s() }}
        draw={(cx: any, size: { width: number; height: number }) => {
          const k = Math.min(size.width, size.height) / 200;
          cx.scale(k, k);
          // The design's (30,30)→(170,170), drawn inside the band's rotate(-45): left to right across the centre.
          const g = cx.createLinearGradient(1.005, 100, 198.995, 100);
          for (const [at, c] of MONOGRAM.stops) g.addColorStop(at, c);
          cx.fillStyle = g;
          cx.fill(path2d("logo:band", MONOGRAM.band));
          cx.fillStyle = lookName() === "light" ? "#18181b" : "#ffffff";
          cx.fill(path2d("logo:planet", MONOGRAM.planet));
        }}
      />
    </View>
  );
}

/** An agent's own mark (`BRAND_PATHS`), filled, `size` points square, in `color`. */
function BrandMark(p: { brand: string; size: number; color: string }) {
  return (
    <Canvas
      style={{ width: p.size, height: p.size, flexShrink: 0 }}
      draw={(cx: any, size: { width: number; height: number }) => {
        const k = Math.min(size.width, size.height) / 24;
        cx.scale(k, k);
        cx.fillStyle = p.color;
        cx.fill(path2d(`brand:${p.brand}`, BRAND_PATHS[p.brand]), "evenodd");
      }}
    />
  );
}

/**
 * An icon by name (`ICONS`), or any one character. A terminal draws its one character; the desktop draws the
 * board's vector (`ICON_PATHS`, 1.7 stroke on a 24 grid, scaled to `size` points: 16 by default), or the
 * character when the name has no drawing.
 */
export function Icon(p: { name: IconName | string; size?: number; tone?: Token; color?: string }) {
  const glyph = (ICONS as Record<string, string>)[p.name] ?? p.name;
  if (desktop) {
    const s = () => p.size ?? 16;
    const ink = () => p.color ?? tone(p.tone ?? "d") ?? palette.d;
    if (!ICON_PATHS[p.name])
      return (
        <View style={{ width: s(), height: s(), alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
          <Text style={{ fontSize: s() - 2, color: ink() }}>{glyph}</Text>
        </View>
      );
    return (
      <Canvas
        style={{ width: s(), height: s(), flexShrink: 0 }}
        draw={(cx: any, size: { width: number; height: number }) => {
          const k = Math.min(size.width, size.height) / 24;
          cx.scale(k, k);
          // Thin strokes vanish under 14 points: hold them near one device point.
          cx.lineWidth = Math.max(1.7, 1.15 / k);
          cx.lineCap = "round";
          cx.lineJoin = "round";
          cx.strokeStyle = ink();
          cx.stroke(path2d(p.name));
        }}
      />
    );
  }
  return <Text style={{ color: p.color ?? tone(p.tone ?? "d") }}>{glyph}</Text>;
}

/**
 * A file's icon by its name (`file-icons.ts`: TypeScript, Rust, `Cargo.toml`, …), in its own colours. The desktop
 * only: a terminal draws the plain file character, as `Icon`. The icon says the type, never the git state.
 */
export function FileIcon(p: { name: string; size?: number }) {
  if (!desktop) return <Icon name="file" />;
  const s = () => p.size ?? 16;
  return (
    <Canvas
      style={{ width: s(), height: s(), flexShrink: 0 }}
      draw={(cx: any, size: { width: number; height: number }) => {
        const id = fileIconId(p.name);
        const { box, parts } = fileIconDrawing(id);
        const k = Math.min(size.width, size.height) / Math.max(box[2], box[3]);
        cx.scale(k, k);
        cx.translate(-box[0], -box[1]);
        parts.forEach((part, i) => {
          cx.fillStyle = part.fill;
          const moved = part.dx !== 0 || part.dy !== 0;
          if (moved) (cx.save(), cx.translate(part.dx, part.dy));
          const path = path2d(`file:${id}:${i}`, part.d);
          if (part.evenodd) cx.fill(path, "evenodd");
          else cx.fill(path);
          if (moved) cx.restore();
        });
      }}
    />
  );
}

/** The desktop's open Modals' closes, innermost last. */
const modals: (() => void)[] = [];
/**
 * Esc that a terminal kept (its own Esc binding wins while it has the keys): closes the innermost open Modal, as
 * its own Esc would. False when none is open. The shells' only, not an extension's.
 */
export function closeInnermost(): boolean {
  const top = modals[modals.length - 1];
  top?.();
  return !!top;
}

/** A Modal is being drawn: the first Field in it takes the focus. */
let focusFirstField = false;
/**
 * A modal over the screen (nsh keeps the name `Dialog` for its own): a title, its content, and a row of buttons (`footer`). `esc` and a press outside
 * call `onClose`. On the desktop it is centred over a dimmed window; in a terminal it is a bordered panel.
 * `size` is its width on the desktop (UX C16, the board's `.o-dialog--*`): sm 480 (a question, a name), md 600 (the
 * default: a form), lg 880 (a list or a page). `width` (points on the desktop, cells in a terminal) is kept for older
 * callers; a desktop caller passes `size`.
 */
export const MODAL_W: Record<ModalSize, number> = { sm: 480, md: 600, lg: 880 };
export type ModalSize = "sm" | "md" | "lg";
export function Modal(p: Kids & { title: string; size?: ModalSize; width?: number; height?: number; bare?: boolean; onClose?: () => void; footer?: any }) {
  if (desktop) {
    // `when: "always"`: esc closes it while one of its fields is being edited, too.
    const close = () => p.onClose?.();
    cleanup(keymap.bind({ escape: close }, { when: "always" }));
    modals.push(close);
    cleanup(() => modals.splice(modals.lastIndexOf(close), 1));
    const box = { width: p.size ? MODAL_W[p.size] : (p.width ?? MODAL_W.md), height: p.height, maxWidth: "100%", maxHeight: p.height ? "100%" : "90%", backgroundColor: ds.panel, borderWidth: 1, borderColor: ds.hair2, borderRadius: radius.xl, flexDirection: "column", overflow: "hidden", boxShadow: ds.shadow };
    // `bare`: the kit's backdrop and box only; the children draw the whole inside (a dialog with its own columns).
    if (p.bare)
      return (
        <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, alignItems: "center", justifyContent: "center", padding: 16, backgroundColor: ds.scrim }} onPress={p.onClose}>
          <View onPress={() => {}} style={box}>
            {p.children}
          </View>
        </View>
      );
    focusFirstField = true;
    const out = (
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, alignItems: "center", justifyContent: "center", padding: 16, backgroundColor: ds.scrim }} onPress={p.onClose}>
        <View onPress={() => {}} style={box}>
          {/* The compact dialog (`.ss-dhdr`/`.ss-dbody`/`.ss-dfoot`): header 40, body 14 with 12 between, footer 44. */}
          <View style={{ ...line(40), gap: 8, paddingLeft: 14, paddingRight: 8, borderBottomWidth: 1, borderColor: ds.hair }}>
            <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, fontWeight: "600", fontSize: fs.body, color: palette.ink }}>{p.title}</Text>
            <IconButton icon="close" size="sm" title="Close" onPress={p.onClose} />
          </View>
          {/* A long body scrolls inside the dialog; the title and the buttons stay. */}
          <Scroll style={{ flexShrink: 1, minHeight: 0 }}>
            <View style={{ padding: 14, gap: 12 }}>{p.children}</View>
          </Scroll>
          {p.footer ? <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, justifyContent: "flex-end", gap: 8, minHeight: 44, paddingVertical: 8, paddingHorizontal: 14, borderTopWidth: 1, borderColor: ds.hair }}>{p.footer}</View> : null}
        </View>
      </View>
    );
    focusFirstField = false;
    return out;
  }
  return (
    <View style={{ borderWidth: 1, borderColor: tone("dd"), width: (p.width ?? 60) * CW }}>
      <View style={row}>
        <Text style={{ flexGrow: 1, fontWeight: "700" }}>{` ${p.title}`}</Text>
        <Close onPress={p.onClose} />
      </View>
      {p.children}
      {p.footer ? <View style={row}>{p.footer}</View> : null}
    </View>
  );
}

/** A key chip (`.kbd`): `k`, or its text child. */
export function Kbd(p: Kids & { k?: string }) {
  if (desktop)
    return (
      <View style={{ ...line(18), minWidth: 18, justifyContent: "center", paddingHorizontal: 5, borderRadius: radius.xs, borderWidth: 1, borderBottomWidth: 2, borderColor: ds.hair2, backgroundColor: palette.bar }}>
        <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, fontWeight: "500", color: palette.d2 }}>{keyText(p.k ?? textOf(p))}</Text>
      </View>
    );
  return <Text style={{ backgroundColor: tone("chip"), color: tone("d2") }}>{` ${p.k ?? textOf(p)} `}</Text>;
}

export type Tint = "ok" | "at" | "er" | "lv" | "ac" | "d";
const TINT: Record<Tint, [Token, Token, Token]> = {
  ok: ["ok", "bgOk", "bgOkP"],
  at: ["at", "bgAt", "bgAtP"],
  er: ["er", "bgEr", "bgErP"],
  lv: ["lv", "bgLv", "bgLv"],
  ac: ["ac", "bgAc", "bgAc"],
  d: ["d", "chip", "chip"],
};
/**
 * A tinted word (`● connected`): `tint` picks the pair (`panel`: over a panel),
 * or `fg`/`bg` give them. The glyph in it reads without colour.
 */
export function Badge(p: { text: string; tint?: Tint; panel?: boolean; fg?: string; bg?: string }) {
  const t = () => (p.tint ? TINT[p.tint] : null);
  const fg = () => (t() ? tone(t()![0]) : p.fg);
  const bg = () => (t() ? tone(p.panel ? t()![2] : t()![1]) : p.bg);
  if (desktop)
    return (
      <View style={{ ...line(18), minWidth: 18, justifyContent: "center", paddingHorizontal: 6, borderRadius: radius.pill, backgroundColor: bg() }}>
        <Text style={{ ...clamp(1), fontSize: fs.badge, fontWeight: "500", color: fg() }}>{p.text}</Text>
      </View>
    );
  return <Text style={{ backgroundColor: bg(), color: fg() }}>{` ${p.text} `}</Text>;
}

/** A chip (`.chip`): a filter or a count; `on` in the accent, bold. */
export function Chip(p: { text: string; on?: boolean; onPress?: () => void }) {
  if (desktop)
    return (
      <View
        onPress={p.onPress}
        hoverStyle={{ borderColor: p.on ? ds.onRing : ds.hair2 }}
        focusVisibleStyle={focusRing()}
        // .o-chip; selected: --ui-line border on --ui-sel, the ink.
        style={{ ...line(22), paddingHorizontal: 8, borderRadius: radius.pill, borderWidth: 1, borderColor: p.on ? ds.onRing : ds.hair, backgroundColor: p.on ? palette.bgAc : palette.bar, cursor: p.onPress ? "pointer" : "default" }}
      >
        <Text style={{ ...clamp(1), fontSize: fs.badge, color: p.on ? palette.ink : palette.d2, fontWeight: p.on ? "500" : "400" }}>{p.text}</Text>
      </View>
    );
  return (
    <Text onPress={p.onPress} style={{ backgroundColor: tone("chip"), color: p.on ? tone("ac") : tone("d2"), fontWeight: p.on ? "700" : "400" }}>
      {colourOn() || !p.on ? ` ${p.text} ` : `[${p.text}]`}
    </Text>
  );
}

/** A row of tabs. */
export function Tabs(p: Kids) {
  if (desktop) return <View style={{ flexDirection: "row", flexShrink: 0, gap: 2, borderBottomWidth: 1, borderColor: ds.hair }}>{p.children}</View>;
  return <View style={row}>{p.children}</View>;
}
/** A tab: the shown one bold on the selection's tint; `glyph` before its title, ✕ after when `onClose`. */
export function Tab(p: { title: string; on?: boolean; glyph?: string; glyphTone?: Token; count?: number; onPress?: () => void; onClose?: () => void }) {
  // `count`: the muted badge after the title; 0 or none shows nothing, over 99 reads 99+.
  const n = () => (p.count && p.count > 0 ? countText(Math.floor(p.count)) : null);
  const bg = () => (p.on ? tone("sel") : undefined);
  if (desktop) {
    const h = hovering();
    return (
      <View onPress={p.onPress} onMouseEnter={h.enter} onMouseLeave={h.leave} focusVisibleStyle={focusRing()} style={{ ...line(27), gap: 6, paddingHorizontal: 10, cursor: "pointer" }}>
        {p.glyph ? <Icon name={p.glyph} size={14} color={tone(p.glyphTone ?? "d")} /> : null}
        <Text style={{ ...clamp(1), fontSize: fs.body, color: p.on || h.on() ? palette.ink : palette.d, fontWeight: p.on ? "500" : "400" }}>{p.title}</Text>
        {n() ? <Badge text={n()!} tint="d" /> : null}
        {p.onClose ? (
          // A 24-point target (UX C9): a 16-point box was hard to hit.
          <View onPress={p.onClose} accessibilityLabel="Close" hoverStyle={{ backgroundColor: palette.chip }} focusVisibleStyle={focusRing()} style={{ ...line(24), width: 24, marginRight: -6, justifyContent: "center", borderRadius: radius.xs, opacity: p.on || h.on() ? 1 : 0.6 }}>
            <Icon name="x" size={12} color={palette.d} />
          </View>
        ) : null}
        {/* The shown tab's line sits on the row's rule (`.o-tab::after`: inset 8, bottom -1, 2 high). */}
        {p.on ? <View style={{ position: "absolute", left: 8, right: 8, bottom: -1, height: 2, borderTopLeftRadius: 2, borderTopRightRadius: 2, backgroundColor: ds.ind }} /> : null}
      </View>
    );
  }
  return (
    <Text style={{ ...clamp(1) }}>
      {p.glyph ? <Text onPress={p.onPress} style={{ color: tone(p.glyphTone ?? "d"), backgroundColor: bg() }}>{` ${p.glyph}`}</Text> : null}
      <Text onPress={p.onPress} style={{ fontWeight: p.on ? "700" : "400", color: p.on ? undefined : tone("d"), backgroundColor: bg() }}>
        {` ${p.title} `}
      </Text>
      {n() ? <Text style={{ color: tone("d"), backgroundColor: bg() }}>{`${n()} `}</Text> : null}
      {p.onClose ? <Text onPress={p.onClose} style={{ color: tone(p.on ? "d" : "dd"), backgroundColor: bg() }}>{"✕ "}</Text> : null}
    </Text>
  );
}

/**
 * A desk tab's ground (the board's `.ss-tab`, UX C15): the shown one on `--bg`, another clear and `--panel-2` under
 * the pointer; the shown one's 2-point accent line at its top is `deskTabLine`. The session strip and a pane's
 * sub-tabs spread it: `<View hoverStyle={deskTab(on).hoverStyle} style={{ ...deskTab(on).style, … }}>`.
 */
export const deskTab = (on: boolean) => ({ style: { backgroundColor: on ? ds.bg : "transparent" }, hoverStyle: on ? undefined : { backgroundColor: palette.bar } });
export const deskTabLine = () => <View style={{ position: "absolute", left: 0, right: 0, top: 0, height: 2, backgroundColor: ds.ind }} />;

/** A segmented choice (`Tree | Flat`): the chosen one in the accent, bold; `[Tree]` without colour. */
export function Toggle(p: { options: string[]; value: string; onChange?: (value: string) => void }) {
  if (desktop)
    return (
      <View style={{ flexDirection: "row", flexShrink: 0, padding: 2, gap: 2, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
        {(p.options ?? []).map((o) => (
          <View
            onPress={() => p.onChange?.(o)}
            hoverStyle={{ backgroundColor: palette.chip }}
            focusVisibleStyle={focusRing()}
            // .o-seg__opt; the chosen one raised: --panel-3 in a --hair-2 ring.
            style={{ ...line(22), justifyContent: "center", paddingHorizontal: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: o === p.value ? ds.hair2 : "transparent", backgroundColor: o === p.value ? palette.chip : "transparent", cursor: "pointer" }}
          >
            <Text style={{ fontSize: fs.badge, color: o === p.value ? palette.ink : palette.d }}>{o}</Text>
          </View>
        ))}
      </View>
    );
  return (
    <Text style={{ ...clamp(1) }}>
      {(p.options ?? []).map((o) => {
        const on = o === p.value;
        return (
          <Text onPress={() => p.onChange?.(o)} style={{ color: on ? tone("ac") : tone("d"), fontWeight: on ? "700" : "400" }}>
            {!colourOn() && on ? `[${o}]` : ` ${o} `}
          </Text>
        );
      })}
    </Text>
  );
}

/** One choice of a `Seg`: its icon, and the word a tooltip and a screen reader say (drawn too with `text`, or with no icon). */
export interface SegOption {
  value: string;
  icon?: IconName | string;
  label: string;
}
/**
 * A segmented switch (`.o-seg--xs`): icons 24 × 24 (`.ss-segi`), the chosen one raised; `text` draws each label after
 * its icon, and an option with no icon is its label alone (24 high, 9 each side, 12 points). Left and right move the
 * choice, as a radio group's do. A terminal draws it as a `Toggle` of the labels.
 */
export function Seg(p: { options: SegOption[]; value: string; onChange?: (value: string) => void; label?: string; text?: boolean }) {
  if (!desktop) {
    const opts = p.options ?? [];
    return <Toggle options={opts.map((o) => o.label)} value={opts.find((o) => o.value === p.value)?.label ?? ""} onChange={(l) => p.onChange?.(opts.find((o) => o.label === l)?.value ?? l)} />;
  }
  const refs: any[] = [];
  const move = (i: number, e: any) => {
    const k = String((e?.nativeEvent ?? e)?.key ?? "");
    const by = k === "ArrowRight" || k === "ArrowDown" ? 1 : k === "ArrowLeft" || k === "ArrowUp" ? -1 : 0;
    const opts = p.options ?? [];
    if (!by || !opts.length) return;
    const j = (i + by + opts.length) % opts.length;
    p.onChange?.(opts[j].value);
    refs[j]?.focus?.();
  };
  return (
    <View role="radiogroup" accessibilityLabel={p.label} style={{ flexDirection: "row", flexShrink: 0, padding: 2, gap: 1, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
      {(p.options ?? []).map((o, i) => {
        const on = () => o.value === p.value;
        const word = p.text || !o.icon;
        return (
          <View
            role="radio"
            focusable
            ref={(r: any) => (refs[i] = r)}
            onKeyDown={(e: any) => move(i, e)}
            accessibilityLabel={o.label}
            accessibilityState={{ checked: on() }}
            tooltip={word ? undefined : tipBody(o.label)}
            onPress={() => p.onChange?.(o.value)}
            hoverStyle={{ backgroundColor: palette.chip }}
            focusVisibleStyle={focusRing()}
            style={{ ...line(24), minWidth: 24, justifyContent: "center", gap: 6, paddingHorizontal: word ? 9 : 0, borderRadius: radius.sm, borderWidth: 1, borderColor: on() ? ds.hair2 : "transparent", backgroundColor: on() ? palette.chip : "transparent", cursor: "pointer" }}
          >
            {o.icon ? <Icon name={o.icon} size={14} color={on() ? palette.ac : palette.d} /> : null}
            {word ? <Text style={{ fontSize: o.icon ? 13 : 12, color: on() ? palette.ink : palette.d }}>{o.label}</Text> : null}
          </View>
        );
      })}
    </View>
  );
}

/** Text at a row's end with its colour: `["+8", "ok"]`. A Rust view sends them as JSON. */
export type Span = [text: string, tone?: Token];

/**
 * A list row: `indent` cells, `glyph`, its text, then `trailing` flush right. Selected: the selection's tint, the
 * glyph in the accent and the text bold (bold alone without colour); `quiet` keeps the glyph's own colour and the
 * text's weight (a list of statuses, where the mark's colour is the news). `bold` is a folder's name.
 * `glyphColor` is a colour of the glyph's own (`#rrggbb`, a brand's), kept when selected and gone without colour.
 *
 * `note` is dim text after the row's own, in the same one-line paragraph: in a narrow panel the note is what is
 * cut, never the text. `trailing` is something short and fixed at the row's end: an element, or spans
 * (`[["+8", "ok"], [" -3", "er"]]`), which end a cell before the edge.
 */
export function Row(
  p: Kids & {
    text?: string;
    note?: string;
    glyph?: string;
    glyphTone?: Token;
    glyphColor?: string;
    indent?: number;
    bold?: boolean;
    quiet?: boolean;
    trailing?: any;
    selected?: boolean;
    dim?: boolean;
    panel?: boolean;
    /** The desktop's compact row (24 points, `--desk-rail-row-h`: its 24-point icon buttons still fit); a terminal row is one cell. */
    dense?: boolean;
    onPress?: () => void;
  },
) {
  const sel = () => tone(p.panel ? "selP" : "sel");
  const loud = () => !!p.selected && !p.quiet;
  const pad = () => " ".repeat(Math.max(0, Number(p.indent) || 0));
  const spans = (): Span[] | null => (Array.isArray(p.trailing) ? (p.trailing as Span[]) : null);
  if (desktop)
    return (
      // `indent` stays in cells for a view written once: a cell is `CW` points here.
      <View
        onPress={p.onPress}
        hoverStyle={{ backgroundColor: p.selected ? sel() : palette.chip }}
        focusVisibleStyle={focusRing()}
        style={{
          ...line(p.dense ? 24 : 28),
          gap: 6,
          paddingLeft: 8 + CW * Math.max(0, Number(p.indent) || 0),
          paddingRight: 10,
          borderLeftWidth: 2,
          borderLeftColor: loud() ? palette.pri : "transparent",
          backgroundColor: p.selected ? sel() : "transparent",
          cursor: p.onPress ? "pointer" : "default",
        }}
      >
        {p.glyph && ICON_PATHS[p.glyph] ? (
          <Icon name={p.glyph} size={14} color={p.glyphColor ?? tone(loud() ? "ac" : (p.glyphTone ?? "d"))} />
        ) : p.glyph ? (
          <Text style={{ width: 14, textAlign: "center", color: p.glyphColor ?? tone(loud() ? "ac" : (p.glyphTone ?? "d")) }}>{p.glyph}</Text>
        ) : null}
        <Text style={{ ...clamp(1), flexGrow: p.note ? 0 : 1, flexShrink: 1, fontWeight: p.bold || loud() ? "600" : "400", color: p.dim ? palette.dd : p.selected ? palette.ink : palette.d2 }}>
          {textOf(p)}
        </Text>
        {p.note ? <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1000, fontSize: fs.meta, color: palette.d }}>{p.note}</Text> : null}
        {spans() ? (
          <Text style={{ ...clamp(1), fontFamily: ds.mono, fontSize: fs.badge }}>
            {spans()!.map(([t, tn]) => (
              <Text style={{ color: tone(tn) }}>{t}</Text>
            ))}
          </Text>
        ) : (
          (p.trailing ?? null)
        )}
      </View>
    );
  return (
    // The press is the text's, never the filled box's: nsh draws a pressable box with a fill as a control, its
    // text in the fill's hue and bold.
    <View hoverStyle={{ backgroundColor: sel() }} style={{ ...row, backgroundColor: p.selected ? sel() : undefined }}>
      {/* One paragraph of spans: a glyph in a Text of its own is laid out as a status dot, a cell apart. */}
      <Text onPress={p.onPress} style={{ ...clamp(1), flexGrow: p.note ? 0 : 1, flexShrink: 1 }}>
        {p.glyph ? (
          <Text style={{ color: p.glyphColor ? (colourOn() ? p.glyphColor : undefined) : tone(loud() ? "ac" : (p.glyphTone ?? "d")) }}>{`${pad()}${p.glyph} `}</Text>
        ) : null}
        <Text style={{ fontWeight: p.bold || loud() ? "700" : "400", color: p.dim ? tone("dd") : undefined }}>{`${p.glyph ? "" : pad()}${textOf(p)}`}</Text>
      </Text>
      {/* The note: a text of its own beside the row's, one line, taking what is left: nsh cuts it there. */}
      {p.note ? (
        <Text onPress={p.onPress} style={{ ...clamp(1), flexGrow: 1, flexShrink: 1000, color: tone("dd") }}>{`  ${p.note}`}</Text>
      ) : null}
      {spans() ? (
        <Text onPress={p.onPress} style={{ ...clamp(1) }}>
          {spans()!.map(([t, tn]) => (
            <Text style={{ color: tone(tn) }}>{t}</Text>
          ))}
          <Text> </Text>
        </Text>
      ) : (
        (p.trailing ?? null)
      )}
    </View>
  );
}

/** A header line (`.bgp`): the title bold, `right` flush right, then the section's rows. */
export function Section(p: Kids & { title: string; right?: any }) {
  if (desktop)
    return (
      <View style={{ flexDirection: "column", flexShrink: 0 }}>
        <View style={{ ...line(30), gap: 6, paddingHorizontal: 10, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, fontSize: fs.badge, fontWeight: "600", color: palette.d }}>{p.title}</Text>
          {p.right ?? null}
        </View>
        {p.children ?? null}
      </View>
    );
  return (
    <View style={{ flexDirection: "column" }}>
      <View style={{ ...row, backgroundColor: tone("bar") }}>
        <Text style={{ ...clamp(1), flexGrow: 1, fontWeight: "700" }}>{` ${p.title}`}</Text>
        {p.right ?? null}
      </View>
      {p.children ?? null}
    </View>
  );
}

/** A git status letter, or ● for a folder holding a change. */
export type Mark = "M" | "A" | "D" | "R" | "?" | "U" | "●" | "";
// A modified file (and a folder holding a change) is the board's change colour on the desktop (`--vcs-modified`);
// a terminal keeps the attention colour its themes have always drawn it in.
export const MARK_TONE: Record<Exclude<Mark, "">, Token> = { M: desktop ? "ch" : "at", A: "ok", "?": "ok", D: "er", U: "er", R: "ch", "●": desktop ? "ch" : "at" };
/** ` M` in its colour (a space first: a lone glyph would sit a cell apart); nothing for no mark. */
export function StatusMark(p: { mark: Mark }) {
  if (desktop)
    return <Text style={{ width: 14, textAlign: "center", fontFamily: ds.mono, fontSize: fs.badge, fontWeight: "600", color: p.mark ? tone(MARK_TONE[p.mark]) : undefined }}>{p.mark}</Text>;
  return <Text style={{ color: p.mark ? tone(MARK_TONE[p.mark]) : undefined }}>{p.mark ? ` ${p.mark}` : ""}</Text>;
}

export type NoticeKind = "ok" | "at" | "er" | "info";
const NOTICE: Record<NoticeKind, [string, Tint]> = { ok: ["✓", "ok"], at: ["◆", "at"], er: ["✗", "er"], info: ["●", "lv"] };
const BANNER: Record<NoticeKind, [IconName, Token]> = { ok: ["check-circle", "ok"], at: ["alert", "at"], er: ["x-circle", "er"], info: ["info", "ch"] };
/** A tinted line: ✓ done, ◆ needs you, ✗ failed, ● info; the glyph reads without colour. */
export function Notice(p: Kids & { kind: NoticeKind; text?: string; panel?: boolean }) {
  const n = () => NOTICE[p.kind] ?? NOTICE.info;
  const t = () => TINT[n()[1]];
  if (desktop) {
    // .o-banner: the mark in the kind's colour, the words in the ink, a ring of the colour at 40%.
    const d = () => BANNER[p.kind] ?? BANNER.info;
    const c = () => palette[d()[1]];
    return (
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, gap: 10, paddingHorizontal: 12, paddingVertical: 10, borderRadius: radius.md, borderWidth: 1, borderColor: `${c()}66`, backgroundColor: `${c()}1a` }}>
        <Icon name={d()[0]} size={16} color={c()} />
        <Text style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: fs.meta, color: palette.ink }}>{textOf(p)}</Text>
      </View>
    );
  }
  return (
    <View style={{ ...row, backgroundColor: tone(p.panel ? t()[2] : t()[1]) }}>
      <Text style={{ ...clamp(1), flexGrow: 1, color: tone(t()[0]) }}>{` ${n()[0]} ${textOf(p)}`}</Text>
    </View>
  );
}

/** nsh's Input, with a muted `label` line above it and a muted placeholder. Every Input prop passes through. */
export function Field(p: { label?: string; [k: string]: any }) {
  // `label` is drawn here, not by nsh's Input (it rejects the prop): unset after the spread. Never split `p` with a
  // rest: that reads every prop once, and a value set from outside (a picked path) no longer reached the field.
  const label = () => p.label;
  if (desktop) {
    const first = focusFirstField;
    focusFirstField = false;
    // .o-field / .o-label / .o-input: an uppercase label, the field on --panel-2; focus turns its border the accent.
    return (
      <View style={{ flexDirection: "column", gap: 4 }}>
        {label() ? <Text style={{ fontSize: fs.badge, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>{String(label()).toUpperCase()}</Text> : null}
        <Input
          autoFocus={first || undefined}
          {...p}
          label={undefined}
          hoverStyle={{ borderColor: ds.hair2 }}
          focusStyle={{ borderColor: ds.ind, ...focusRing() }}
          style={{ height: 28, paddingHorizontal: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, color: palette.ink, fontSize: fs.body, placeholderColor: palette.d, ...(p.style ?? {}) }}
        />
      </View>
    );
  }
  return (
    <View style={{ flexDirection: "column" }}>
      {label() ? <Muted>{` ${label()}`}</Muted> : null}
      {/* The placeholder muted (`--ink-3`): in the ink it read as text already typed. */}
      <Input {...p} label={undefined} style={{ placeholderColor: tone("d"), ...(p.style ?? {}) }} />
    </View>
  );
}

/** A rule `width` cells long (`--ink-4`). */
export function Divider(p: { width?: number; tone?: Token }) {
  // A hairline as wide as its box; `width` (cells) only when a view asks for a length.
  if (desktop) return <View style={{ height: 1, flexShrink: 0, alignSelf: p.width ? "flex-start" : "stretch", width: p.width ? p.width * CW : undefined, backgroundColor: p.tone ? tone(p.tone) : ds.hair }} />;
  return (
    <Text style={{ ...clamp(1), color: tone(p.tone ?? "dd") }}>
      {"─".repeat(Math.max(0, p.width ?? 80))}
    </Text>
  );
}
export const Rule = Divider;

/** A file's git state, as a tree row draws it (the board's `--vcs-*`). */
export type GitState = "modified" | "added" | "untracked" | "deleted" | "renamed" | "conflicted" | "ignored";
/** Each state's colour (`--vcs-*`): conflicted the attention colour, deleted and untracked muted, ignored dim. */
export const VCS: Record<GitState, Token> = { conflicted: "at", modified: "ch", renamed: "ch", added: "ok", deleted: "d", untracked: "d", ignored: "dd" };
/** Each state's letter at a file row's end. */
export const VCS_LETTER: Record<GitState, string> = { conflicted: "U", modified: "M", renamed: "R", added: "A", deleted: "D", untracked: "?", ignored: "!" };
const MARK_STATE: Record<Exclude<Mark, "">, GitState> = { M: "modified", A: "added", D: "deleted", R: "renamed", "?": "untracked", U: "conflicted", "●": "modified" };
/**
 * The state a folder takes from what it holds: the strongest, in `VCS`'s order (a conflict over a change over an
 * addition over a deletion over a new file over an ignored one); none when nothing it holds changed.
 */
export function strongest(states: (GitState | undefined)[]): GitState | undefined {
  const order = Object.keys(VCS) as GitState[];
  let best = order.length;
  for (const s of states) if (s) best = Math.min(best, order.indexOf(s));
  return order[best];
}
/** What a tree row shows of git: its state, the lines added and removed, and (a folder) how many changed under it. */
export interface GitInfo {
  state?: GitState;
  add?: number;
  del?: number;
  count?: number;
}
/** A checkbox's three states: `some` is a group or a folder with part of what it holds checked. */
export type CheckState = "on" | "off" | "some";

/**
 * A tree's row on the desktop (`.o-tree__row`, the board's file tree): 22 high, 14 a level; the chevron, a folder or
 * file icon, the name in its git state's colour (struck through when deleted, the row dimmed when ignored), `hint`
 * muted after it, then `+a −d`, a file's letter or a folder's count. `check` puts a checkbox first, indented with the
 * row (the first level's at the left edge). A terminal draws the indent, ▸/▾, the name and the letter.
 */
export function TreeRow(p: {
  label: string;
  depth: number;
  folder?: boolean;
  open?: boolean;
  git?: GitInfo;
  /** Folders keep a plain name; a file's takes its state's colour (M blue, A or new green, D muted and struck, U the conflict's). */
  plainName?: boolean;
  hint?: string;
  selected?: boolean;
  disabled?: boolean;
  check?: CheckState;
  /** What a screen reader says for the checkbox. */
  checkName?: string;
  onCheck?: () => void;
  onPress?: () => void;
}) {
  const st = () => p.git?.state;
  // Plain: a file's name takes its state's colour (a new one green, tracked or not); a folder's never does.
  const plain = () => (p.folder || !st() ? undefined : st() === "untracked" ? palette.ok : tone(VCS[st()!]));
  const ink = () => (p.plainName ? plain() : st() ? tone(VCS[st()!]) : p.disabled ? tone("dd") : undefined);
  if (!desktop)
    return (
      <View style={{ flexDirection: "row" }}>
        <Text onPress={p.onPress}>{"  ".repeat(p.depth) + (p.folder ? (p.open ? "▾ " : "▸ ") : "  ")}</Text>
        <Text onPress={p.onPress} style={{ ...clamp(1), flexGrow: 1, color: ink(), fontWeight: p.selected ? "700" : "400" }}>{p.label}</Text>
        {st() && !p.folder ? <Text style={{ color: ink() }}>{` ${VCS_LETTER[st()!]}`}</Text> : null}
      </View>
    );
  const n = (v?: number) => (v && v > 0 ? v : 0);
  // The letter and the count keep the state's colour even when the name is plain.
  const vcs = () => (st() ? tone(VCS[st()!]) : undefined);
  return (
    <View
      onPress={p.onPress}
      accessibilityState={{ selected: !!p.selected, expanded: p.folder ? !!p.open : undefined }}
      hoverStyle={{ backgroundColor: p.selected ? palette.sel : palette.chip }}
      style={{
        ...line(22),
        gap: 6,
        paddingLeft: p.check ? 6 : 10 + 14 * p.depth,
        paddingRight: 8,
        borderLeftWidth: 2,
        borderLeftColor: p.selected ? ds.ind : "transparent",
        backgroundColor: p.selected ? palette.sel : "transparent",
        opacity: st() === "ignored" ? 0.62 : 1,
        cursor: p.disabled ? "default" : "pointer",
      }}
    >
      {p.check ? (
        <View style={{ marginLeft: 14 * p.depth, marginRight: -4, flexShrink: 0 }}>
          <Check state={p.check} name={p.checkName ?? p.label} onChange={() => p.onCheck?.()} disabled={p.disabled} />
        </View>
      ) : null}
      {p.folder ? <Icon name={p.open ? "chevron-down" : "chevron-right"} size={12} color={palette.dd} /> : <View style={{ width: 12, flexShrink: 0 }} />}
      {p.folder ? <Icon name={p.open ? "folder-open" : "folder"} size={14} color={st() ? palette.d : palette.dd} /> : <FileIcon name={p.label} size={16} />}
      <Text
        style={{
          ...clamp(1),
          flexGrow: p.hint ? 0 : 1,
          flexShrink: 1,
          minWidth: 0,
          fontSize: fs.meta,
          fontWeight: p.folder ? "500" : "400",
          // plain: files --ink, folders --ink-2 (selected or not), as the dialog's `.ss-chg .ss-tree` rules.
          color: ink() ?? (p.plainName ? (p.folder ? palette.d2 : palette.ink) : p.selected ? palette.ink : palette.d2),
          textDecorationLine: st() === "deleted" ? "line-through" : "none",
        }}
      >
        {p.label}
      </Text>
      {p.hint ? <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1000, minWidth: 0, fontSize: fs.badge, color: palette.d }}>{p.hint}</Text> : null}
      {n(p.git?.add) ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: palette.ok }}>{`+${p.git!.add}`}</Text> : null}
      {n(p.git?.del) ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: palette.er }}>{`−${p.git!.del}`}</Text> : null}
      {p.folder ? (
        p.git?.count ? (
          // `.ss-ftn`: a pill; deleted and new keep the ink, the rest their state's colour.
          <View style={{ ...line(16), minWidth: 16, justifyContent: "center", paddingHorizontal: 5, borderRadius: radius.md, backgroundColor: palette.chip }}>
            <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, fontWeight: "500", color: st() === "deleted" || st() === "untracked" || !st() ? palette.d2 : vcs() }}>{`${p.git.count}`}</Text>
          </View>
        ) : null
      ) : st() ? (
        <Text style={{ width: 14, flexShrink: 0, textAlign: "center", fontFamily: ds.mono, fontSize: fs.badge, fontWeight: "600", color: vcs() }}>{VCS_LETTER[st()!]}</Text>
      ) : null}
    </View>
  );
}

/** What a Tree's `renderItem` is given (nsh's TreeEntry): the item, never its state. */
export interface TreeEntry {
  id: string;
  label: string;
  depth: number;
  folder: boolean;
  disabled: boolean;
}
/**
 * nsh's Tree with Orrery's row: one ▸/▾ for a folder (the row draws it, so the
 * Tree draws none), the label, then `mark(entry)` as a StatusMark. A
 * `renderItem` of the view's own replaces the row; every other prop passes through.
 */
export function Tree(p: {
  items: unknown[];
  expanded?: string[];
  mark?: (e: TreeEntry) => Mark;
  /** The desktop row's git state, counts and a folder's count (`strongest` of what it holds); else `mark`'s. */
  git?: (e: TreeEntry) => GitInfo | undefined;
  /** A checkbox before the row, indented with it; `onCheck` hears its press. */
  check?: (e: TreeEntry) => CheckState | undefined;
  onCheck?: (e: TreeEntry) => void;
  renderItem?: (e: TreeEntry) => any;
  [k: string]: any;
}) {
  if (p.renderItem) return <NshTree {...p} />;
  const open = (id: string) => (p.expanded ?? []).includes(id);
  const DeskRow = (r: { e: TreeEntry }) => {
    const m = p.mark?.(r.e) ?? "";
    const git = () => p.git?.(r.e) ?? (m ? { state: MARK_STATE[m] } : undefined);
    return <TreeRow label={r.e.label} depth={r.e.depth} folder={r.e.folder} open={open(r.e.id)} disabled={r.e.disabled} git={git()} check={p.check?.(r.e)} onCheck={p.onCheck ? () => p.onCheck!(r.e) : undefined} />;
  };
  if (desktop) return <NshTree {...p} renderItem={(e: TreeEntry) => <DeskRow e={e} />} />;
  const CellRow = (r: { e: TreeEntry }) => (
    <View style={{ flexDirection: "row" }}>
      <Text>{"  ".repeat(r.e.depth) + (r.e.folder ? ((p.expanded ?? []).includes(r.e.id) ? "▾ " : "▸ ") : "  ")}</Text>
      <Text style={{ flexGrow: 1, color: r.e.disabled ? tone("dd") : undefined }}>{r.e.label}</Text>
      <StatusMark mark={p.mark?.(r.e) ?? ""} />
    </View>
  );
  return <NshTree {...p} renderItem={(e: TreeEntry) => <CellRow e={e} />} />;
}

// ── Layout ──────────────────────────────────────────────────────────────────────────────────────────────────
// Gaps are in points; a terminal takes whole cells of them (a row is `CH`, a column `CW`), so a small gap is none.

/** Children in a column (`.o-stack`), `gap` points apart (12 by default). */
export function Stack(p: Kids & { gap?: number; style?: any }) {
  const gap = () => (desktop ? (p.gap ?? 12) : Math.floor((p.gap ?? 0) / CH) * CH);
  return <View style={{ flexDirection: "column", minWidth: 0, gap: gap(), ...(p.style ?? {}) }}>{p.children}</View>;
}
/** Children in a row (`.o-row`), centred on its line, `gap` points apart (8 by default). */
export function Columns(p: Kids & { gap?: number; align?: "center" | "flex-start" | "flex-end" | "stretch"; style?: any }) {
  const gap = () => (desktop ? (p.gap ?? 8) : Math.floor((p.gap ?? CW) / CW) * CW);
  return <View style={{ flexDirection: "row", alignItems: p.align ?? "center", minWidth: 0, gap: gap(), ...(p.style ?? {}) }}>{p.children}</View>;
}
/** Empty room: `size` points (whole cells in a terminal), or all that is left. */
export function Spacer(p: { size?: number }) {
  if (p.size == null) return <View style={{ flexGrow: 1, flexBasis: 0 }} />;
  if (desktop) return <View style={{ width: p.size, height: p.size, flexShrink: 0 }} />;
  return <View style={{ width: Math.floor(p.size / CW) * CW, height: Math.floor(p.size / CH) * CH, flexShrink: 0 }} />;
}

// ── Menus ───────────────────────────────────────────────────────────────────────────────────────────────────
// nsh/base keeps `Menu` and `MenuItem`: these are `MenuList`, `MenuRow`, `MenuRule`.

/** The menu's raised surface (`.o-menu`): `--elev`, a hairline, radius 8, the shadow, 4 inside. */
const menuSurface = () => ({ padding: 4, backgroundColor: ds.elev, borderWidth: 1, borderColor: ds.hair2, borderRadius: radius.md, boxShadow: ds.shadow });
/** An item under the pointer or the keys (`.o-menu__item:hover`, `[data-active]`). */
const menuLit = () => ({ backgroundColor: ds.elevHover });

/**
 * A menu's box (`.o-menu`): the raised surface of a context menu or a dropdown. It only draws: place it with
 * `style` (`position: "absolute"`); `openMenu` draws one with the keys and the placing done. `width` is points on
 * the desktop (180 at least), cells in a terminal.
 */
export function MenuList(p: Kids & { width?: number; style?: any }) {
  if (desktop)
    return <View style={{ flexDirection: "column", minWidth: p.width ?? 180, maxWidth: Math.max(320, p.width ?? 0), ...menuSurface(), ...(p.style ?? {}) }}>{p.children}</View>;
  return <View style={{ flexDirection: "column", borderWidth: 1, borderColor: tone("dd"), backgroundColor: tone("bar"), width: p.width ? p.width * CW : undefined, ...(p.style ?? {}) }}>{p.children}</View>;
}

/** An item's line (desktop): icon 14, text 13 cut with an ellipsis, keys, ✓, a submenu's chevron; 24 high. */
function ItemLine(p: { text: string; icon?: IconName | string; keys?: string; checked?: boolean; danger?: boolean; disabled?: boolean; sub?: boolean; lit?: () => boolean }) {
  const ink = () => (p.danger ? palette.er : p.lit?.() ? palette.ink : palette.d);
  return (
    // A long label ends in an ellipsis; its tooltip says it whole.
    <View tooltip={p.text.length > 36 ? tipBody(p.text) : undefined} style={{ ...line(24), gap: 8, paddingHorizontal: 8, opacity: p.disabled ? 0.45 : 1 }}>
      {p.icon ? <Icon name={p.icon} size={14} color={ink()} /> : <View style={{ width: 14, flexShrink: 0 }} />}
      <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, minWidth: 0, fontSize: fs.meta, color: p.danger ? palette.er : palette.ink }}>{p.text}</Text>
      {p.keys ? <Text style={{ flexShrink: 0, paddingLeft: 16, fontFamily: ds.mono, fontSize: fs.tag, color: palette.d }}>{p.keys}</Text> : null}
      {p.checked ? <Icon name="check" size={14} color={palette.ac} /> : null}
      {p.sub ? <Icon name="chevron-right" size={12} color={palette.dd} /> : null}
    </View>
  );
}

/**
 * One choice of a menu (`.o-menu__item`): an icon then the text (the house rule), `keys` dim at the right, ✓
 * when `checked`; `danger` in the delete colour; `disabled` dims it and takes no press.
 */
export function MenuRow(p: { text: string; icon?: IconName | string; keys?: string; checked?: boolean; danger?: boolean; disabled?: boolean; onPress?: () => void }) {
  const press = () => (p.disabled ? undefined : p.onPress?.());
  if (desktop) {
    const h = hovering();
    return (
      <View
        onPress={press}
        onMouseEnter={h.enter}
        onMouseLeave={h.leave}
        style={{ borderRadius: radius.sm, flexShrink: 0, backgroundColor: h.on() && !p.disabled ? ds.elevHover : "transparent", cursor: p.disabled ? "default" : "pointer" }}
      >
        <ItemLine text={p.text} icon={p.icon} keys={p.keys} checked={p.checked} danger={p.danger} disabled={p.disabled} lit={h.on} />
      </View>
    );
  }
  const glyph = () => (p.icon ? ((ICONS as Record<string, string>)[p.icon] ?? p.icon) : " ");
  return (
    <View style={row}>
      <Text onPress={press} style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, color: p.disabled ? tone("dd") : p.danger ? tone("er") : undefined }}>
        {` ${glyph()} ${p.text}`}
      </Text>
      {p.keys ? <Text style={{ color: tone("dd") }}>{` ${p.keys}`}</Text> : null}
      <Text style={{ color: tone("ac") }}>{p.checked ? " ✓ " : "   "}</Text>
    </View>
  );
}
/** A rule between a menu's groups (`.o-menu__sep`). */
export function MenuRule() {
  if (desktop) return <View style={{ height: 1, marginVertical: 4, marginHorizontal: 4, flexShrink: 0, backgroundColor: ds.hair }} />;
  return (
    <Text style={{ ...clamp(1), color: tone("dd") }}>
      {"─".repeat(200)}
    </Text>
  );
}
/** A group's title in a menu (`.o-menu__label`): small capitals, dim. */
export function MenuLabel(p: { text: string }) {
  if (desktop) return <Text style={{ ...clamp(1), height: 22, paddingTop: 6, paddingHorizontal: 8, fontSize: fs.tag, letterSpacing: 1.2, color: palette.d, flexShrink: 0 }}>{p.text.toUpperCase()}</Text>;
  return <Text style={{ ...clamp(1), color: tone("dd") }}>{` ${p.text}`}</Text>;
}

// ── The menu a press opens (desktop) ───────────────────────────────────────────────────────────────────────────
// One drawn menu for every context menu and "…" menu: nsh's ContextMenu gives the keys (Up, Down, Home, End,
// Enter, Space, Right into a submenu, Left out, Esc, a letter), the placing (it flips at the window's edges) and
// the press outside; this draws the board's items and says where it is (`menuRects`), so a host can cut that
// part out of the child windows over the shell (the desktop's views).

/** A menu's entries: an item (a submenu when it has `sub`), a rule, or a group's title. */
export type MenuEntry = MenuItemEntry | "sep" | { section: string };
export interface MenuItemEntry {
  id: string;
  label: string;
  /** A kit icon: every item leads with one (the house rule). */
  icon?: IconName | string;
  /** Its shortcut, as the keys are written (`F2`, `ctrl+w`). */
  keys?: string;
  danger?: boolean;
  disabled?: boolean;
  /** ✓ at its end: the choice that holds now. */
  checked?: boolean;
  sub?: MenuEntry[];
  /** Greyed as `disabled`, but it can still be chosen (an added item whose extension stopped says how to start it). */
  dim?: boolean;
}
/** Where a menu opens: under this box, in the window's points (a pointer is a box of 1). */
export type MenuAt = { x: number; y: number; w?: number; h?: number };
type Box = { x: number; y: number; w: number; h: number };
const isItem = (e: MenuEntry): e is MenuItemEntry => typeof e === "object" && "id" in e;
const entryH = (e: MenuEntry) => (e === "sep" ? 9 : isItem(e) ? 24 : 22);
/** A list's height: its entries, the padding (4) and the hairline (1) on both sides. */
const listH = (l: MenuEntry[]) => l.reduce((n, e) => n + entryH(e), 10);
/** One width for a menu and its submenus, from their longest line: 180 to 320 points (a longer label is cut). */
export function menuWidth(list: MenuEntry[]): number {
  let w = 0;
  const walk = (l: MenuEntry[]) =>
    l.forEach((e) => {
      if (e === "sep") return;
      if (!isItem(e)) return void (w = Math.max(w, 16 + e.section.length * 8.5));
      w = Math.max(w, 30 + e.label.length * 7 + (e.keys ? 16 + e.keys.length * 7 : 0) + (e.checked || e.sub ? 22 : 0) + 8);
      if (e.sub) walk(e.sub);
    });
  walk(list);
  return Math.round(Math.max(180, Math.min(320, w + 10)));
}

interface Opened {
  id: number;
  entries: MenuEntry[];
  pick: (id: string) => void;
  at: MenuAt;
  onClose?: (picked: string | null) => void;
}
const opened = signal<Opened | null>(null);
let serial = 0;
/** Where the open menu and its open submenu are drawn, in the window's points; empty while none is open. */
export const menuRects = signal<Box[]>([]);
/** The window's size: a submenu's side is chosen against it. */
const room = () => {
  const s = nshAll.windowSize();
  return { w: s.width, h: s.height };
};

/**
 * Opens a menu under `at` (one at a time: one open closes); `pick` gets the id chosen, after the menu has gone.
 * `onClose` hears it go, with the id chosen or null. Desktop only, with `MenuHost` mounted once.
 */
export function openMenu(entries: MenuEntry[], pick: (id: string) => void, at: MenuAt, onClose?: (picked: string | null) => void) {
  const was = nshAll.untracked(opened);
  opened.set({ id: ++serial, entries, pick, at, onClose });
  was?.onClose?.(null);
}
/** Closes the open menu, nothing chosen (a press on another window, the window losing the focus). */
export function closeMenu() {
  const was = nshAll.untracked(opened);
  if (!was) return;
  opened.set(null);
  menuRects.set([]);
  was.onClose?.(null);
}
/** A menu is open. */
export const menuOpen = () => opened() !== null;
/** The open menu's keys, for a host whose focus stays in a control that keeps them (an agent's terminal). */
let keyed: ((key: string) => void) | null = null;
/**
 * A key for the open menu, named as the keymap names it (`up`, `down`, `home`, `end`, `enter`, `space`, `left`,
 * `right`, `escape`, or one character): what a terminal that kept the focus was typed while the menu is open.
 * False when no menu is open.
 */
export function menuKey(key: string): boolean {
  if (!keyed || !nshAll.untracked(opened)) return false;
  keyed(key);
  return true;
}

/** Where `openMenu`'s menus are drawn: mount it once in the window. */
export function MenuHost() {
  // No size: the window's corner, where a menu's anchor is placed from.
  return (
    <View style={{ position: "fixed", left: 0, top: 0, width: 0, height: 0, pointerEvents: "box-none" }}>
      <Each of={opened() ? [opened()!] : []} key={(m: Opened) => String(m.id)}>
        {(m: () => Opened) => <OpenMenu m={m()} />}
      </Each>
    </View>
  );
}

function OpenMenu(p: { m: Opened }) {
  const m = p.m;
  // Its anchor takes the keys first, then the app opens it, so nsh puts them on its first item; closed, they go
  // back to the anchor, and `onClose` moves them on. A control that keeps them anyway (an agent's terminal) hands
  // them over through `menuKey`, which walks the same items.
  const live = signal(false);
  let closing = false;
  let anchored = false;
  const anchor = (r: any) => {
    if (!r || anchored) return;
    anchored = true;
    setTimeout(() => {
      r.focus?.();
      setTimeout(() => !closing && live.set(true), 0);
    }, 0);
  };
  let picked: string | null = null;
  const width = menuWidth(m.entries);
  const main = signal<Box | null>(null);
  // The open submenu: its entry's place in the menu (one level of submenus).
  const sub = signal<number | null>(null);
  // Where `menuKey` is: an entry's place in the menu, and in the open submenu (-1: none yet).
  const at = signal(-1);
  const subAt = signal(-1);
  // nsh says where the menu went, not its submenu: that one is worked out as nsh places it (level with its item, on
  // the side with room).
  nshAll.effect(() => {
    const b = main();
    if (!b) return;
    const k = sub();
    const e = k === null ? null : m.entries[k];
    if (!e || !isItem(e) || !e.sub) return menuRects.set([b]);
    const h = listH(e.sub);
    // Its first item level with the one that opened it: its top is the item's, less its own padding and hairline.
    const top = b.y + m.entries.slice(0, k!).reduce((n, x) => n + entryH(x), 0);
    const y = Math.max(0, Math.min(top, room().h - h));
    const x = b.x + b.w + width <= room().w ? b.x + b.w : Math.max(0, b.x - width);
    menuRects.set([b, { x, y, w: width, h }]);
  });
  const finish = () => {
    if (nshAll.untracked(opened)?.id !== m.id) return;
    keyed = null;
    opened.set(null);
    menuRects.set([]);
    m.onClose?.(picked);
    if (picked !== null) m.pick(picked);
  };
  // Closed by nsh (a pick, Esc, a press outside) or by a key: gone on the next turn, not inside nsh's own handler.
  const done = () => {
    if (closing) return;
    closing = true;
    live.set(false);
    setTimeout(finish, 0);
  };
  const isOpen = (e: any) => (typeof e === "boolean" ? e : !!e?.open);

  // The keys a terminal handed over: up and down skip rules, titles and dimmed items; a letter goes to the next item
  // it starts; right opens a submenu, left and escape close it; enter and space choose.
  const usable = (l: MenuEntry[]) => l.map((e, i) => (isItem(e) && !e.disabled ? i : -1)).filter((i) => i >= 0);
  const step = (l: MenuEntry[], from: number, by: number) => {
    const u = usable(l);
    if (!u.length) return -1;
    const i = u.indexOf(from);
    return i < 0 ? (by > 0 ? u[0] : u[u.length - 1]) : u[(i + by + u.length) % u.length];
  };
  const typed = (l: MenuEntry[], from: number, ch: string) => {
    const u = usable(l);
    const start = Math.max(0, u.indexOf(from) + 1);
    return [...u.slice(start), ...u.slice(0, start)].find((i) => (l[i] as MenuItemEntry).label.toLowerCase().startsWith(ch)) ?? from;
  };
  const choose = (e: MenuEntry | undefined, open: (k: number) => void, k: number) => {
    if (!e || !isItem(e) || e.disabled) return;
    if (e.sub) return open(k);
    picked = e.id;
    done();
  };
  keyed = (key: string) => {
    const k = nshAll.untracked(sub);
    const inner = k !== null ? (m.entries[k] as MenuItemEntry).sub! : null;
    const l = inner ?? m.entries;
    const cur = inner ? subAt : at;
    const openSub = (i: number) => (sub.set(i), at.set(i), subAt.set(step((m.entries[i] as MenuItemEntry).sub!, -1, 1)));
    const now = nshAll.untracked(cur);
    if (key === "escape" || (key === "left" && inner)) return inner ? (sub.set(null), subAt.set(-1)) : done();
    if (key === "down") return cur.set(step(l, now, 1));
    if (key === "up") return cur.set(step(l, now, -1));
    if (key === "home") return cur.set(step(l, -1, 1));
    if (key === "end") return cur.set(step(l, -1, -1));
    if (key === "right" && !inner && now >= 0 && (l[now] as MenuItemEntry).sub) return openSub(now);
    if (key === "enter" || key === "space") return choose(l[now], openSub, now);
    if (key.length === 1) cur.set(typed(l, now, key.toLowerCase()));
  };
  nshAll.cleanup(() => {
    if (keyed && nshAll.untracked(opened)?.id !== m.id) return;
    keyed = null;
  });

  const items = (l: MenuEntry[], level: number) =>
    l.map((e, k) => {
      if (e === "sep") return <NshMenuSeparator style={{ height: 1, marginVertical: 4, marginHorizontal: 4, flexShrink: 0, backgroundColor: ds.hair }} />;
      if (!isItem(e)) return <MenuLabel text={e.section} />;
      const keyedHere = () => (level === 0 ? at() : subAt()) === k;
      const look = () => ({ borderRadius: radius.sm, flexShrink: 0, ...(keyedHere() ? menuLit() : {}) });
      const line = <ItemLine text={e.label} icon={e.icon} keys={e.keys} checked={e.checked} danger={e.danger} disabled={e.disabled || e.dim} sub={!!e.sub} />;
      if (e.sub)
        return (
          <NshSubmenu
            disabled={!!e.disabled}
            open={sub() === k}
            onOpenChange={(o: any) => (isOpen(o) ? sub.set(k) : nshAll.untracked(sub) === k && (sub.set(null), subAt.set(-1)))}
            trigger={
              <View accessibilityLabel={e.label} hoverStyle={menuLit()} focusStyle={menuLit()} style={look()}>
                {line}
              </View>
            }
          >
            <View testID="submenu">{items(e.sub, level + 1)}</View>
          </NshSubmenu>
        );
      return (
        <NshMenuItem
          disabled={!!e.disabled}
          checked={e.checked}
          accessibilityLabel={e.label}
          onSelect={() => (picked = e.id)}
          hoverStyle={e.disabled ? undefined : menuLit()}
          focusStyle={e.disabled ? undefined : menuLit()}
          style={look()}
        >
          {line}
        </NshMenuItem>
      );
    });
  const a = m.at;
  return (
    <NshContextMenu
      open={live()}
      onOpenChange={(o: any) => (isOpen(o) ? undefined : done())}
      onPosition={(e: any) => {
        const b = e?.bounds;
        if (b) main.set({ x: Math.round(b.origin.x), y: Math.round(b.origin.y), w: Math.round(b.size.width), h: Math.round(b.size.height) });
      }}
      popupStyle={{ width, ...menuSurface() }}
      trigger={<View focusable ref={anchor} style={{ position: "absolute", left: a.x, top: a.y, width: Math.max(1, a.w ?? 1), height: Math.max(1, a.h ?? 1), pointerEvents: "none" }} />}
    >
      {/* Taller than the window less 16 points (many added items, decision 0190): it scrolls inside. */}
      <Scroll testID="menu-scroll" style={{ maxHeight: Math.max(48, room().h - 16), flexShrink: 1 }}>
        <View testID="menu">{items(m.entries, 0)}</View>
      </Scroll>
    </NshContextMenu>
  );
}

/** A hint shown while the pointer rests on `children` (`.o-tip`), on the desktop; a terminal shows the children only. */
export function Tip(p: Kids & { text: string }) {
  if (desktop) return <View tooltip={tipBody(p.text)}>{p.children}</View>;
  return <View>{p.children}</View>;
}

// ── Choices ─────────────────────────────────────────────────────────────────────────────────────────────────

/** `group`: a heading drawn over the first option of each run that names it (the window only). */
export type PickOption = string | { value: string; label?: string; icon?: IconName | string; group?: string };
const optGroup = (o: PickOption | undefined) => (o && typeof o !== "string" ? o.group : undefined);
const optValue = (o: PickOption) => (typeof o === "string" ? o : o.value);
const optLabel = (o: PickOption) => (typeof o === "string" ? o : (o.label ?? o.value));
/**
 * A dropdown (`.o-select`; nsh keeps `Select`): the chosen option and a chevron; a press (or Enter, Space, Down)
 * lists the options under it as a menu, the chosen one checked, a filter field over them past ten. A terminal draws
 * ` value ▾ ` and a press moves to the next option. `width` is in cells (`CW` points each); `label` is what a screen
 * reader says for it. `onOpenChange` hears the list open and close.
 */
export function Pick(p: { options: PickOption[]; value: string; onChange?: (value: string) => void; placeholder?: string; width?: number; disabled?: boolean; onOpenChange?: (open: boolean) => void; label?: string }) {
  const current = () => (p.options ?? []).find((o) => optValue(o) === p.value);
  const shown = () => (current() ? optLabel(current()!) : (p.placeholder ?? ""));
  if (desktop) {
    const open = signal(false);
    const set = (o: boolean) => {
      if ((p.disabled && o) || nshAll.untracked(open) === o) return;
      open.set(o);
      p.onOpenChange?.(o);
    };
    const choose = (v: string) => {
      set(false);
      if (v !== p.value) p.onChange?.(v);
    };
    // More than ten: a field over the list keeps the ones whose label holds what is typed.
    const query = signal("");
    const many = () => (p.options ?? []).length > 10;
    const listed = () => {
      const q = query().trim().toLowerCase();
      return q ? (p.options ?? []).filter((o) => optLabel(o).toLowerCase().includes(q)) : (p.options ?? []);
    };
    return (
      <NshMenu
        open={open()}
        onOpenChange={(o: any) => {
          const on = typeof o === "boolean" ? o : !!o?.open;
          if (!on) (query.set(""), menuRects.set([]));
          set(on);
        }}
        onPosition={(e: any) => {
          const b = e?.bounds;
          if (b) menuRects.set([{ x: Math.round(b.origin.x), y: Math.round(b.origin.y), w: Math.round(b.size.width), h: Math.round(b.size.height) }]);
        }}
        placement="bottom"
        align="start"
        offset={4}
        popupStyle={{ minWidth: Math.max(180, p.width ? p.width * CW : 0), maxWidth: Math.max(320, p.width ? p.width * CW : 0), maxHeight: 320, ...menuSurface() }}
        trigger={
          <View
            accessibilityLabel={p.label}
            hoverStyle={{ borderColor: ds.hair2 }}
            focusVisibleStyle={{ borderColor: ds.ind, ...focusRing() }}
            style={{
              ...line(28),
              gap: 8,
              width: p.width ? p.width * CW : undefined,
              paddingLeft: 10,
              paddingRight: 8,
              borderRadius: radius.sm,
              borderWidth: 1,
              borderColor: open() ? ds.ind : ds.hair,
              backgroundColor: palette.bar,
              opacity: p.disabled ? 0.5 : 1,
              cursor: p.disabled ? "default" : "pointer",
            }}
          >
            <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: fs.body, color: current() ? palette.ink : palette.d }}>{shown()}</Text>
            <Icon name="chevron-down" size={14} color={palette.d} />
          </View>
        }
      >
        <View testID="menu">
          {many() ? (
            <Input
              value={query()}
              autoFocus
              placeholder="Filter"
              accessibilityLabel="Filter the choices"
              onChange={({ value }: any) => query.set(value)}
              style={{ height: 24, marginBottom: 4, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, color: palette.ink, fontSize: fs.meta, placeholderColor: palette.d }}
            />
          ) : null}
          {listed().map((o, i, all) => (
            <>
            {optGroup(o) && optGroup(o) !== optGroup(all[i - 1]) ? <Text style={{ height: 22, paddingHorizontal: 8, paddingTop: 5, fontSize: fs.tag, fontWeight: "600", letterSpacing: 0.6, color: palette.d }}>{optGroup(o)!.toUpperCase()}</Text> : null}
            <NshMenuItem
              checked={optValue(o) === p.value}
              accessibilityLabel={optLabel(o)}
              onSelect={() => choose(optValue(o))}
              hoverStyle={menuLit()}
              focusStyle={menuLit()}
              style={{ borderRadius: radius.sm, flexShrink: 0 }}
            >
              <ItemLine text={optLabel(o)} icon={typeof o === "string" ? undefined : o.icon} checked={optValue(o) === p.value} />
            </NshMenuItem>
            </>
          ))}
          {many() && !listed().length ? <Text style={{ height: 24, paddingHorizontal: 8, paddingTop: 4, fontSize: fs.meta, color: palette.d }}>No match</Text> : null}
        </View>
      </NshMenu>
    );
  }
  const next = () => {
    const opts = p.options ?? [];
    if (p.disabled || !opts.length) return;
    const i = opts.findIndex((o) => optValue(o) === p.value);
    p.onChange?.(optValue(opts[(i + 1) % opts.length]));
  };
  const fit = () => (p.width ? shown().slice(0, Math.max(0, p.width - 4)).padEnd(Math.max(0, p.width - 4)) : shown());
  return (
    <Text onPress={next} style={{ ...clamp(1), backgroundColor: tone("chip"), color: p.disabled ? tone("dd") : current() ? undefined : tone("d") }}>
      {` ${fit()} ▾ `}
    </Text>
  );
}

/** An on/off switch (`.o-switch`; nsh keeps `Switch`), its label after it. A terminal draws `[on]` / `[off]`. */
export function OnOff(p: { on: boolean; label?: string; onChange?: (on: boolean) => void; disabled?: boolean }) {
  const flip = () => (p.disabled ? undefined : p.onChange?.(!p.on));
  if (desktop)
    return (
      <View onPress={flip} focusVisibleStyle={focusRing()} style={{ ...line(22), gap: 8, opacity: p.disabled ? 0.45 : 1, cursor: p.disabled ? "default" : "pointer" }}>
        <View style={{ width: 34, height: 19, flexShrink: 0, borderRadius: radius.pill, borderWidth: 1, borderColor: p.on ? palette.pri : ds.hair2, backgroundColor: p.on ? palette.pri : palette.chip }}>
          <View style={{ position: "absolute", top: 1, left: p.on ? 16 : 1, width: 15, height: 15, borderRadius: radius.md, backgroundColor: p.on ? palette.onPri : palette.d, boxShadow: ds.knob }} />
        </View>
        {p.label ? <Text style={{ fontSize: fs.meta, color: palette.ink }}>{p.label}</Text> : null}
      </View>
    );
  return (
    <Text onPress={flip} style={{ ...clamp(1) }}>
      <Text style={{ color: p.disabled ? tone("dd") : p.on ? tone("ac") : tone("d"), fontWeight: p.on ? "700" : "400" }}>{p.on ? "[on] " : "[off]"}</Text>
      {p.label ? <Text style={{ color: p.disabled ? tone("dd") : undefined }}>{` ${p.label}`}</Text> : null}
    </Text>
  );
}

/**
 * A view writes one of its own settings (`[extensions.<its id>] <key>` in config.toml): the host checks the key and
 * the value against its manifest's `[settings]`. A refusal comes back as words, never a throw.
 */
export function saveSetting(key: string, value: string): Promise<{ ok: true } | { ok: false; why: string }> {
  return (host.call("orrery.app", { op: "setSetting", key, value }) as Promise<unknown>).then(
    () => ({ ok: true as const }),
    (e: unknown) => {
      const m = e instanceof Error ? e.message : String(e);
      try {
        const r = JSON.parse(m)?.refused;
        if (r) return { ok: false as const, why: `${r.why}. ${r.fix}` };
      } catch {
        // the host's own words
      }
      return { ok: false as const, why: m };
    },
  );
}

/**
 * A checkbox (`ds-checkbox`; nsh keeps `Checkbox`), its label after it. `state` is on, off or `some` (a group with
 * part of it checked: a dash); `checked` and `mixed` say the same. A press asks for on (off when it is on). `name` is
 * what a screen reader says when no label is drawn. A terminal draws `[✓]`, `[-]`, `[ ]`.
 */
export function Check(p: { checked?: boolean; mixed?: boolean; state?: CheckState; label?: string; name?: string; onChange?: (checked: boolean) => void; disabled?: boolean }) {
  const st = (): CheckState => p.state ?? (p.checked ? "on" : p.mixed ? "some" : "off");
  const flip = () => (p.disabled ? undefined : p.onChange?.(st() !== "on"));
  if (desktop) {
    const h = hovering();
    const filled = () => st() !== "off";
    // The quieter box: a 15-point hairline on the panel, the muted accent when checked; a 24-point press area.
    return (
      <View
        onPress={flip}
        onMouseEnter={h.enter}
        onMouseLeave={h.leave}
        role="checkbox"
        accessibilityLabel={p.label ?? p.name}
        accessibilityState={{ checked: st() === "on" ? true : st() === "some" ? "mixed" : false, disabled: !!p.disabled }}
        focusVisibleStyle={{ boxShadow: `0 0 0 2px ${ds.ind}` }}
        style={{ ...line(24), minWidth: 24, justifyContent: p.label ? "flex-start" : "center", gap: 8, borderRadius: radius.xs, opacity: p.disabled ? 0.45 : 1, cursor: p.disabled ? "default" : "pointer" }}
      >
        <View
          style={{
            width: 15,
            height: 15,
            flexShrink: 0,
            alignItems: "center",
            justifyContent: "center",
            borderRadius: radius.xs,
            borderWidth: 1,
            borderColor: filled() ? ds.checkFill : h.on() && !p.disabled ? palette.d : ds.checkLine,
            backgroundColor: filled() ? ds.checkFill : ds.panel,
          }}
        >
          {filled() ? <Icon name={st() === "on" ? "check" : "minus"} size={11} color={ds.checkOn} /> : null}
        </View>
        {p.label ? <Text style={{ fontSize: fs.body, color: palette.ink }}>{p.label}</Text> : null}
      </View>
    );
  }
  return (
    <Text onPress={flip} style={{ ...clamp(1) }}>
      <Text style={{ color: p.disabled ? tone("dd") : st() !== "off" ? tone("ac") : tone("d") }}>{st() === "on" ? "[✓]" : st() === "some" ? "[-]" : "[ ]"}</Text>
      {p.label ? <Text style={{ color: p.disabled ? tone("dd") : undefined }}>{` ${p.label}`}</Text> : null}
    </Text>
  );
}

// ── Data ────────────────────────────────────────────────────────────────────────────────────────────────────

/** A column of a `TableView`: `width` in cells (`CW` points each on the desktop); without one it shares what is left. */
export interface TableColumn {
  key: string;
  title: string;
  width?: number;
  align?: "left" | "right";
  mono?: boolean;
  /** With `scroll`: it stays at the left while the others scroll under it. */
  fixed?: boolean;
}
/** The rows of a `TableView` that scrolls (`scroll`): how many there are, and those of a range (`to` left out), asked as they come in view. */
export interface TableScroll {
  count: number;
  rows(from: number, to: number): Record<string, any>[];
  /** The row to bring into view and select, from 0; a new number moves there again. */
  show?: number;
  /** The row to put first in view, from 0, nothing selected: where it was left (`onFirst`); a new number moves there again. */
  first?: number;
  /** The first row in view, each time it is another. */
  onFirst?(row: number): void;
}
type TableProps = { columns: TableColumn[]; rows?: Record<string, any>[]; scroll?: TableScroll; sortable?: boolean; onPress?: (row: Record<string, any>, index: number) => void; empty?: string };
/** A cell on its one line: a line end is `⏎`, and 1,000 letters at most (no column is that wide). */
const cellText = (v: any) => (v == null ? "" : String(v).slice(0, 1000).replace(/\r\n?|\n/g, "⏎"));
/** A cell as it is copied: whole, its line ends, tabs and other control signs a space, so a paste in a terminal runs nothing. */
const cellCopy = (v: any) => String(v ?? "").replace(/[\x00-\x1f\x7f-\x9f\u2028\u2029]+/g, " ");
/** Rows held above and below those in view: a turn of the wheel shows rows, not gaps. */
const ROWS_AROUND = 50;

/** `TableView` with `scroll` on the desktop, over nsh's `DataTable`, which makes only the cells in view. */
function ScrollTable(p: TableProps) {
  const columns = () => p.columns ?? [];
  const count = () => p.scroll?.count ?? 0;
  const table = signal<any>(undefined);
  const laid = signal(false);
  const held = signal({ from: 0, to: 2 * ROWS_AROUND });
  const data = computed(() => {
    const { from, to } = held();
    const keys = columns().map((c) => c.key);
    return (p.scroll?.rows(from, Math.min(to, count())) ?? []).map((r) => Object.fromEntries(keys.map((k) => [k, cellText(r[k])])));
  });
  let inView = { start: 0, end: 0 };
  const seen = (r: { start: number; end: number }) => {
    const moved = r.start !== inView.start;
    inView = r;
    if (r.end <= r.start) return;
    laid.set(true);
    if (moved) untracked(() => p.scroll?.onFirst?.(r.start));
    const { from, to } = untracked(held);
    const near = ROWS_AROUND / 2;
    if ((r.start < from + near && from > 0) || (r.end > to - near && to < untracked(count))) held.set({ from: Math.max(0, r.start - ROWS_AROUND), to: r.end + ROWS_AROUND });
  };

  // The keys are ours, not the DataTable's, so its focus is given back at once: its copy takes a cell as it is drawn
  // (`⏎`, cut) and empties the clipboard for a cell scrolled away. Ours takes the text from `rows` (`cellCopy`).
  const keepKeys = () => void untracked(table)?.blur();
  let picked: { row: number; column?: number } | null = null;
  const pick = (row: number, column?: number) => {
    picked = column === undefined ? { row } : { row, column };
    void untracked(table)?.select(picked);
  };
  const move = (rows: number, cols: number) =>
    untracked(() => {
      const last = count() - 1;
      const at = picked ?? { row: inView.start, column: 0 };
      // Nothing picked yet: an arrow picks the first cell in view, a page or an end moves from there.
      const by = (n: number) => (picked || Math.abs(n) > 1 ? n : 0);
      const clip = (n: number, max: number) => Math.max(0, Math.min(max, n));
      if (last < 0) return;
      const column = at.column === undefined && !cols ? undefined : clip((at.column ?? 0) + by(cols), columns().length - 1);
      pick(clip(at.row + by(rows), last), column);
    });
  const page = () => Math.max(2, inView.end - inView.start - 1);
  const copy = () => {
    if (!picked) return;
    const { row, column } = picked;
    const r = untracked(() => p.scroll?.rows(row, row + 1)[0]);
    const cells = untracked(columns).filter((_, i) => column === undefined || i === column);
    const text = r ? cells.map((c) => cellCopy(r[c.key])).join("\t") : "";
    // An empty cell leaves the clipboard as it is.
    if (text) host.call("orrery.app", { op: "run", name: "clipboard", args: [text] }).then(null, () => {});
  };
  cleanup(
    keymap.bind(
      {
        up: () => move(-1, 0),
        down: () => move(1, 0),
        left: () => move(0, -1),
        right: () => move(0, 1),
        pageup: () => move(-page(), 0),
        pagedown: () => move(page(), 0),
        home: () => move(0, -Infinity),
        end: () => move(0, Infinity),
        "mod+home": () => move(-Infinity, 0),
        "mod+end": () => move(Infinity, 0),
      },
      { when: "notEditing", repeat: true },
    ),
  );
  cleanup(keymap.bind("mod+c", copy, { when: "notEditing" }));

  let shown: number | undefined;
  let first: number | undefined;
  let again: ReturnType<typeof setTimeout> | undefined;
  // nsh cuts a scroll short on rows it has not laid out yet: each is said once more, a no-op when the row is there.
  effect(() => {
    const row = p.scroll?.show;
    if (!table() || !laid() || row === shown) return;
    shown = row;
    clearTimeout(again);
    if (row === undefined) return;
    pick(row);
    again = setTimeout(() => picked?.row === row && pick(row, picked.column), 100);
  });
  effect(() => {
    const row = p.scroll?.first;
    if (!table() || !laid() || row === first) return;
    first = row;
    clearTimeout(again);
    if (row === undefined) return;
    const go = () => void untracked(table)?.scrollToRow(row);
    go();
    again = setTimeout(() => inView.start === row || go(), 100);
  });
  cleanup(() => clearTimeout(again));

  // `look()`: the colours are read again when the theme changes.
  const styles = () => (
    look(),
    {
      root: { backgroundColor: ds.panel },
      header: { borderBottomWidth: 1, borderColor: ds.hair2 },
      headerCell: { paddingHorizontal: 12, fontWeight: "500", color: palette.d },
      row: { borderBottomWidth: 1, borderColor: ds.hair },
      rowHover: { backgroundColor: palette.chip },
      rowSelected: { backgroundColor: palette.selP },
      cell: { paddingHorizontal: 12, color: palette.d2 },
      cellSelected: { backgroundColor: palette.selP, color: palette.ink },
      fixedEdge: { width: 1, backgroundColor: ds.hair2 },
      resizeHandle: { backgroundColor: ds.hair },
    }
  );
  return (
    <DataTable
      ref={(r: any) => {
        // Of the tables nsh made, only the one it kept answers.
        void r?.visibleRows?.().then((v: { start: number; end: number }) => (table.set(r), seen(v)), () => {});
      }}
      style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, minWidth: 0 }}
      styles={styles()}
      fontFamily={ds.ui}
      fontSize={fs.meta}
      rowHeight={28}
      headerHeight={32}
      columns={columns().map((c) => ({ key: c.key, title: cellText(c.title), align: c.align === "right" ? "end" : "start", fixed: !!c.fixed, ...(c.width ? { width: c.width * CW } : {}) }))}
      rowCount={count()}
      dataStart={held().from}
      data={data()}
      cellSelectable
      columnSelectable={false}
      rowHeader={false}
      movableColumns={false}
      empty={p.empty ? <Text style={{ paddingVertical: 8, paddingHorizontal: 12, fontSize: fs.meta, color: palette.d }}>{p.empty}</Text> : undefined}
      onVisibleRowsChange={(e: { range: { start: number; end: number } }) => seen(e.range)}
      onSelectionChange={(e: { selection?: { row?: number; column?: number } | null }) => {
        const s = e.selection;
        picked = typeof s?.row === "number" ? { row: s.row, ...(typeof s.column === "number" ? { column: s.column } : {}) } : null;
        keepKeys();
      }}
      onContextMenu={keepKeys}
      onRowPress={keepKeys}
    />
  );
}
/**
 * A table (`.o-table`; nsh keeps `Table`): a header, then a row per item; a cell is the row's value at the
 * column's key (text, a number, or an element). `sortable`: pressing a header sorts by it, again reverses it.
 * `onPress` hears a row; `empty` is the line shown with no rows.
 *
 * `scroll` in place of `rows` is for thousands of rows, on the desktop only (a terminal draws no row of it): it fills
 * its box, keeps its titles in view, scrolls both ways and asks for the rows in view and 50 around them. Its cells are
 * text, on one line. The arrows, Page Up and Down, Home and End (with ctrl: the first and last row) move the picked
 * cell and ctrl+c copies all of it, a line end or a tab as a space, so one a view; `sortable` and `onPress` do nothing
 * there.
 */
export function TableView(p: TableProps) {
  if (desktop && p.scroll) return ScrollTable(p);
  const sort = signal<{ key: string; desc: boolean } | null>(null);
  const press = (key: string) => {
    if (!p.sortable) return;
    const s = sort();
    sort.set(s?.key === key ? { key, desc: !s.desc } : { key, desc: false });
  };
  const rows = () => sortRows(p.rows ?? [], sort());
  const arrow = (key: string) => (sort()?.key === key ? (sort()!.desc ? " ▾" : " ▴") : "");
  const cellBox = (c: TableColumn) => (c.width ? { width: c.width * CW, flexShrink: 0 } : { flexGrow: 1, flexBasis: 0, minWidth: 0 });
  const shown = (v: any) => (v == null ? "" : typeof v === "string" || typeof v === "number" ? String(v) : null);
  if (desktop)
    return (
      <View style={{ flexDirection: "column", minWidth: 0, borderTopWidth: 1, borderBottomWidth: 1, borderColor: ds.hair }}>
        <View style={{ flexDirection: "row", flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair2 }}>
          {(p.columns ?? []).map((c) => (
            <View onPress={() => press(c.key)} style={{ ...cellBox(c), paddingVertical: 6, paddingHorizontal: 12, alignItems: c.align === "right" ? "flex-end" : "flex-start", cursor: p.sortable ? "pointer" : "default" }}>
              <Text style={{ ...clamp(1), fontSize: fs.meta, fontWeight: "500", color: sort()?.key === c.key ? palette.ink : palette.d }}>{c.title + arrow(c.key)}</Text>
            </View>
          ))}
        </View>
        {rows().length === 0 && p.empty ? <Text style={{ paddingVertical: 8, paddingHorizontal: 12, fontSize: fs.meta, color: palette.d }}>{p.empty}</Text> : null}
        {rows().map((r, i) => (
          <View
            onPress={p.onPress ? () => p.onPress!(r, i) : undefined}
            hoverStyle={{ backgroundColor: palette.chip }}
            style={{ flexDirection: "row", flexShrink: 0, borderTopWidth: i ? 1 : 0, borderColor: ds.hair, cursor: p.onPress ? "pointer" : "default" }}
          >
            {(p.columns ?? []).map((c) => (
              <View style={{ ...cellBox(c), paddingVertical: 6, paddingHorizontal: 12, alignItems: c.align === "right" ? "flex-end" : "flex-start" }}>
                {shown(r[c.key]) != null ? (
                  <Text style={{ ...clamp(1), fontSize: fs.meta, color: palette.d2, fontFamily: c.mono ? ds.mono : undefined }}>{shown(r[c.key])}</Text>
                ) : (
                  r[c.key]
                )}
              </View>
            ))}
          </View>
        ))}
      </View>
    );
  return (
    <View style={{ flexDirection: "column" }}>
      <View style={row}>
        {(p.columns ?? []).map((c) => (
          <Text onPress={() => press(c.key)} style={{ ...clamp(1), ...cellBox(c), fontWeight: "700", color: tone("d"), textAlign: c.align ?? "left" }}>{` ${c.title}${arrow(c.key)}`}</Text>
        ))}
      </View>
      {rows().length === 0 && p.empty ? <Muted>{` ${p.empty}`}</Muted> : null}
      {rows().map((r, i) => (
        <View style={row}>
          {(p.columns ?? []).map((c) =>
            shown(r[c.key]) != null ? (
              <Text onPress={p.onPress ? () => p.onPress!(r, i) : undefined} style={{ ...clamp(1), ...cellBox(c), textAlign: c.align ?? "left" }}>{` ${shown(r[c.key])}`}</Text>
            ) : (
              <View style={cellBox(c)}>{r[c.key]}</View>
            ),
          )}
        </View>
      ))}
    </View>
  );
}
/** `rows` ordered by `sort` (numbers as numbers, the rest as text); a copy, the input untouched. */
export function sortRows<R extends Record<string, any>>(rows: R[], sort: { key: string; desc?: boolean } | null | undefined): R[] {
  const list = [...rows];
  if (!sort) return list;
  const val = (r: R) => (typeof r[sort.key] === "number" ? r[sort.key] : String(r[sort.key] ?? "").toLowerCase());
  return list.sort((a, b) => (val(a) < val(b) ? -1 : val(a) > val(b) ? 1 : 0) * (sort.desc ? -1 : 1));
}

/**
 * An empty state (`.o-empty`): an icon in a well, one line, an optional dim `body`, at most one `action` (an
 * element: a Button). A terminal draws ` ○ line` dim and the action under it.
 * `tone: "error"` is a failure, never a calm empty (UX C20): the well and its icon in `--sem-del` (`x-circle` unless
 * `icon` says otherwise), ` ✗ line` in a terminal. The body says what to do; the action is Try again.
 */
export function Empty(p: { text: string; icon?: IconName | string; body?: string; action?: any; tone?: "error" }) {
  const failed = () => p.tone === "error";
  if (desktop)
    return (
      <View style={{ flexDirection: "column", alignItems: "center", justifyContent: "center", gap: 8, paddingVertical: 16, paddingHorizontal: 8 }}>
        <View style={{ width: 40, height: 40, alignItems: "center", justifyContent: "center", marginBottom: 4, borderRadius: radius.lg, borderWidth: 1, borderColor: failed() ? palette.er : ds.hair, backgroundColor: failed() ? palette.bgEr : palette.bar }}>
          <Icon name={p.icon ?? (failed() ? "x-circle" : "box")} size={16} color={failed() ? palette.er : palette.d} />
        </View>
        <Text style={{ fontSize: fs.body, fontWeight: "500", color: palette.ink, textAlign: "center" }}>{p.text}</Text>
        {p.body ? <Text style={{ maxWidth: 360, fontSize: fs.meta, color: palette.d, textAlign: "center" }}>{p.body}</Text> : null}
        {p.action ? <View style={{ flexDirection: "row", gap: 8, marginTop: 8 }}>{p.action}</View> : null}
      </View>
    );
  return (
    <View style={{ flexDirection: "column" }}>
      <Text style={{ ...clamp(1), color: tone(failed() ? "er" : "d") }}>{` ${failed() ? "✗" : "○"} ${p.text}`}</Text>
      {p.body ? <Text style={{ color: tone("dd") }}>{`   ${p.body}`}</Text> : null}
      {p.action ? <View style={{ ...row, paddingLeft: 3 * CW }}>{p.action}</View> : null}
    </View>
  );
}

/** The old ADE's reading look (`.rte-view` and `.md-box` at density 1) as nsh TextView's part styles. */
function mdParts() {
  look();
  const cell = { paddingVertical: 8, paddingHorizontal: 12, fontSize: fs.meta, lineHeight: 19, color: palette.d2, borderLeftWidth: 1, borderColor: ds.hair };
  const head = (fontSize: number, lineHeight: number, color = palette.ink) => ({ fontSize, lineHeight, fontWeight: "500", color, letterSpacing: -0.01 * fontSize });
  const small = (color: string) => ({ ...head(16, 22, color), textTransform: "uppercase", letterSpacing: 0.96 });
  return {
    root: { fontFamily: ds.ui, fontSize: fs.body, lineHeight: 22, color: palette.d2 },
    paragraph: { fontSize: fs.body, lineHeight: 22 },
    heading1: head(28, 34),
    heading2: head(20, 26),
    heading3: head(18, 24),
    heading4: head(14, 22),
    heading5: small(palette.d2),
    heading6: small(palette.d),
    strong: { color: palette.ink, fontWeight: "600" },
    link: { color: palette.ac },
    code: { fontFamily: ds.mono, fontSize: fs.meta, backgroundColor: palette.chip, color: palette.ac },
    blockquote: { borderLeftWidth: 2, borderColor: ds.onRing, paddingVertical: 4, paddingLeft: 12, color: palette.d },
    listMarker: { color: palette.d2 },
    taskMarker: { borderColor: ds.checkLine },
    taskMarkerChecked: { backgroundColor: ds.checkFill, borderColor: ds.checkFill, color: ds.checkOn },
    codeBlock: { backgroundColor: palette.bar, borderWidth: 1, borderColor: ds.hair, borderRadius: radius.md },
    codeBlockCode: { fontFamily: ds.mono, fontSize: fs.badge, lineHeight: 19, color: palette.d2, paddingHorizontal: 12, paddingVertical: 10 },
    table: { borderWidth: 1, borderLeftWidth: 0, borderColor: ds.hair, borderRadius: radius.md, backgroundColor: palette.bar, overflow: "hidden" },
    tableRow: { borderTopWidth: 1, borderColor: ds.hair },
    tableHead: { borderTopWidth: 0, backgroundColor: palette.chip },
    tableCell: cell,
    tableHeaderCell: { ...cell, fontWeight: "500", color: palette.ink },
    rule: { borderColor: ds.hair },
  };
}

/** A fence longer than any run of backticks in `code`, so the code cannot close it. */
const fenceFor = (code: string) => "`".repeat(Math.max(3, ...(code.match(/`+/g) ?? []).map((r) => r.length + 1)));

/** `.md-box.fence`: the card, its language in a header strip, the code highlighted by nsh's TextView. */
function CodeCard(p: { language?: string; code: string; scrollbar?: boolean }) {
  const f = fenceFor(p.code);
  return (
    <View style={{ flexDirection: "column", borderWidth: 1, borderColor: ds.hair, borderRadius: radius.md, backgroundColor: palette.bar, overflow: "hidden" }}>
      {p.language ? (
        <Text style={{ ...clamp(1), paddingHorizontal: 10, paddingVertical: 6, fontSize: fs.badge, color: palette.d, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair }}>{p.language}</Text>
      ) : null}
      <TextView markdown={`${f}${p.language ?? ""}\n${p.code}\n${f}`} selectable codeBlockScrollbar={p.scrollbar ?? true} styles={{ ...mdParts(), codeBlock: { borderWidth: 0, backgroundColor: palette.bar } }} />
    </View>
  );
}

/**
 * A Markdown image on the desktop: `load` gives what nsh's Image shows (a `data:` URL, an https URL) or nothing.
 * At its natural size, held to the column, never upscaled; its alt text in the muted colour when it cannot be shown
 * (nothing while it loads), never a broken box.
 */
function MdImage(p: { image: { src: string; alt?: string }; load: (src: string) => Promise<string | undefined> }) {
  const src = signal<string | null | undefined>(undefined);
  const size = signal<{ width: number; height: number } | null>(null);
  p.load(p.image.src).then((s) => src.set(s ?? null), () => src.set(null));
  const alt = p.image.alt?.trim() || "image";
  return (
    <View style={{ flexDirection: "column", alignItems: "flex-start" }}>
      {src() ? (
        <View style={{ width: size()?.width ?? 1, maxWidth: "100%" }}>
          <Image
            src={src()}
            testID="md-image"
            accessibilityLabel={alt}
            onLoad={(e: { size?: { width: number; height: number } }) => (e?.size?.width && e.size.height ? size.set(e.size) : src.set(null))}
            onError={() => src.set(null)}
            style={size() ? { width: "100%", aspectRatio: size()!.width / size()!.height, objectFit: "contain", borderRadius: radius.md } : { width: 1, height: 1, opacity: 0 }}
          />
        </View>
      ) : src() === null ? (
        <Text style={{ fontSize: fs.body, lineHeight: 22, color: palette.d }}>{alt}</Text>
      ) : null}
    </View>
  );
}

/**
 * A Markdown document (GitHub's: tables, task lists, alerts). On the desktop in the old ADE's reading look: headings
 * in its sizes, code in cards with their language, tables in a bordered box; raw HTML shows as text; YAML front
 * matter shows as a small yaml card. A terminal draws nsh's own form. Links open outside the app (`links="open"`).
 * `loadImage`: what an image's `src` shows as (see `MdImage`); without it the desktop draws nsh's own image.
 * `links="report"`: a link only calls `onLinkPress` (the caller opens it). `scrollbars={false}`: tables and code
 * blocks draw no sideways bar of their own (the caller scrolls them in its own view).
 */
export function Markdown(p: {
  markdown: string;
  selectable?: boolean;
  onLinkPress?: (e: { url?: string }) => void;
  loadImage?: (src: string) => Promise<string | undefined>;
  links?: "open" | "report";
  scrollbars?: boolean;
  onSelectionChange?: (e: { text?: string; start?: number; bounds?: unknown; pageBounds?: unknown }) => void;
}) {
  const links = p.links === "report" ? undefined : "open";
  const bars = p.scrollbars ?? true;
  if (!desktop) return <TextView markdown={p.markdown} links={links} selectable={p.selectable} onLinkPress={p.onLinkPress} onSelectionChange={p.onSelectionChange} tableScrollbar={bars} codeBlockScrollbar={bars} />;
  const load = p.loadImage;
  return (
    <TextView
      markdown={p.markdown}
      links={links}
      selectable={p.selectable}
      onLinkPress={p.onLinkPress}
      onSelectionChange={p.onSelectionChange}
      tableScrollbar={bars}
      codeBlockScrollbar={bars}
      options={{ html: false, frontmatter: true }}
      styles={mdParts()}
      renderCodeBlock={(b: { language?: string; code: string }) => <CodeCard language={b.language} code={b.code} scrollbar={bars} />}
      renderCustom={(n: { name: string; text: string }) => (n.name === "frontmatter" ? <CodeCard language="yaml" code={n.text} /> : <Text>{n.text}</Text>)}
      renderImage={load ? (img: { src: string; alt?: string }) => <MdImage image={img} load={load} /> : undefined}
    />
  );
}

/**
 * Loading (`.o-skel`): `rows` bars as tall as the rows that replace them (2 by default), so nothing jumps; `text`
 * says what is being fetched. A terminal draws ` … text` dim.
 */
export function Loading(p: { text?: string; rows?: number }) {
  if (desktop)
    return (
      <View style={{ flexDirection: "column", gap: 10, paddingVertical: 8 }}>
        {p.text ? <Text style={{ fontSize: fs.meta, color: palette.d }}>{p.text}</Text> : null}
        {Array.from({ length: Math.max(0, p.rows ?? 2) }, (_, i) => (
          <View style={{ flexDirection: "row", gap: 10 }}>
            <View style={{ width: [140, 90, 120][i % 3], height: 11, borderRadius: radius.sm, backgroundColor: palette.bar }} />
            <View style={{ width: [64, 120, 48][i % 3], height: 11, borderRadius: radius.sm, backgroundColor: palette.bar }} />
          </View>
        ))}
      </View>
    );
  return <Text style={{ ...clamp(1), color: tone("d") }}>{` … ${p.text ?? "Loading"}`}</Text>;
}

/**
 * A view's toolbar (UX C19): the row under its tabs, `TOOLBAR_H` high, its rule under it; the children left to right
 * (a `<View style={{ flexGrow: 1 }} />` pushes the rest right). Desktop only: a terminal draws the children on one row.
 */
export function ViewBar(p: Kids & { style?: any }) {
  if (desktop)
    return <View style={{ ...line(TOOLBAR_H), gap: 6, paddingLeft: 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair, ...(p.style ?? {}) }}>{p.children}</View>;
  return <View style={{ ...row, ...(p.style ?? {}) }}>{p.children}</View>;
}

/** A search box (`.o-input-wrap` with its icon): nsh's Input after a search icon; every Input prop passes through. */
export function SearchField(p: { placeholder?: string; [k: string]: any }) {
  if (desktop)
    return (
      <View style={{ ...line(28), flexShrink: 1, minWidth: 0 }}>
        <Input
          placeholder={p.placeholder ?? "Search"}
          {...p}
          hoverStyle={{ borderColor: ds.hair2 }}
          focusStyle={{ borderColor: ds.ind, ...focusRing() }}
          style={{ flexGrow: 1, height: 28, paddingLeft: 32, paddingRight: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, color: palette.ink, fontSize: fs.body, placeholderColor: palette.d, ...(p.style ?? {}) }}
        />
        <View style={{ position: "absolute", left: 10, top: 7 }}>
          <Icon name="search" size={14} color={palette.d} />
        </View>
      </View>
    );
  return (
    <View style={row}>
      <Text style={{ color: tone("d") }}>{" ⌕ "}</Text>
      <Input placeholder={p.placeholder ?? "Search"} {...p} style={{ flexGrow: 1, placeholderColor: tone("d"), ...(p.style ?? {}) }} />
    </View>
  );
}

/**
 * A drag handle between two panes: `vertical` stands between columns (drag sideways), else between rows.
 * `onDrag(dx, dy)` hears the distance from where the press went down, on every move; `onEnd(dx, dy)` the last.
 * The caller resizes what it divides. A terminal draws its one-cell rule.
 */
export function Splitter(p: { vertical?: boolean; onDrag?: (dx: number, dy: number) => void; onEnd?: (dx: number, dy: number) => void }) {
  let x0 = 0;
  let y0 = 0;
  const pageX = (e: any) => Number(e?.pageX ?? e?.nativeEvent?.pageX ?? 0);
  const pageY = (e: any) => Number(e?.pageY ?? e?.nativeEvent?.pageY ?? 0);
  const drag = signal(false);
  const handlers = {
    onStartShouldSetResponder: () => true,
    onResponderTerminationRequest: () => false,
    onResponderGrant: (e: any) => {
      x0 = pageX(e);
      y0 = pageY(e);
      drag.set(true);
    },
    onResponderMove: (e: any) => p.onDrag?.(pageX(e) - x0, pageY(e) - y0),
    onResponderRelease: (e: any) => {
      drag.set(false);
      p.onEnd?.(pageX(e) - x0, pageY(e) - y0);
    },
    onResponderTerminate: () => drag.set(false),
  };
  if (desktop) {
    const h = hovering();
    const lit = () => drag() || h.on();
    return (
      // A 7-point band takes the drag; the 1-point rule in it turns the accent while held or under the pointer.
      <View
        {...handlers}
        onMouseEnter={h.enter}
        onMouseLeave={h.leave}
        style={{
          flexShrink: 0,
          alignSelf: "stretch",
          alignItems: "center",
          justifyContent: "center",
          flexDirection: p.vertical ? "row" : "column",
          ...(p.vertical ? { width: 7, marginHorizontal: -3 } : { height: 7, marginVertical: -3 }),
          cursor: p.vertical ? "col-resize" : "row-resize",
          zIndex: 1,
        }}
      >
        <View style={{ alignSelf: "stretch", ...(p.vertical ? { width: lit() ? 2 : 1 } : { height: lit() ? 2 : 1 }), backgroundColor: lit() ? ds.ind : ds.hair }} />
      </View>
    );
  }
  return (
    <View {...handlers} style={p.vertical ? { width: CW, alignSelf: "stretch", flexShrink: 0, overflow: "hidden" } : { height: CH, alignSelf: "stretch", flexShrink: 0, overflow: "hidden" }}>
      <Text style={{ ...clamp(p.vertical ? undefined : 1), color: drag() ? tone("ac") : tone("dd") }}>
        {p.vertical ? "│\n".repeat(200) : "─".repeat(400)}
      </Text>
    </View>
  );
}

// ── Threads (decision 0217) ─────────────────────────────────────────────────

/** Who wrote: you in the accent, agents and extensions in one of four (`--lane-2` to `-5`, the same in both themes). */
const WHO = ["#5e8fb8", "#67a888", "#c09a54", "#b8798f"];
/** The colour of a comment's writer (`MarkBy.tone`), or `undefined` without colour. */
export const whoTone = (t: number): string | undefined => (colourOn() ? (WHO[t - 1] ?? palette.pri) : undefined);
const comments = (n: number) => (n === 1 ? "1 comment" : `${n} comments`);

/**
 * A thread's circle (`.th-pin`): how many comments it has, in the colour of who began it; `✓` on a quiet ground once
 * resolved. `size` is its width (24); `on` rings it, its card open; `text` stands in it in place of the count, the number
 * of a spot on a picture. A terminal draws `(3)`.
 */
export function ThreadMark(p: { of: ThreadInfo; size?: number; on?: boolean; text?: string; onPress?: (e?: any) => void }) {
  const done = () => p.of.state === "resolved";
  const text = () => (done() ? "✓" : (p.text ?? countText(p.of.comments)));
  const said = () => `${p.text ? `Number ${p.text}, ` : ""}${comments(p.of.comments)}, begun by ${p.of.by.label}${done() ? ", resolved" : p.of.toSend ? `, ${p.of.toSend} to send` : ""}`;
  const who = () => (done() ? undefined : whoTone(p.of.by.tone));
  if (!desktop) return <Text onPress={p.onPress} style={{ color: who() ?? tone("d") }}>{`(${text()})`}</Text>;
  const z = () => p.size ?? 24;
  return (
    <View
      onPress={p.onPress}
      accessibilityLabel={said()}
      tooltip={tip(said())}
      focusVisibleStyle={focusRing()}
      style={{
        width: z(),
        height: z(),
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: radius.pill,
        backgroundColor: who() ?? palette.chip,
        boxShadow: `0 0 0 2px ${ds.panel}${p.on ? `, 0 0 0 4px ${who() ?? ds.ring}` : ""}, 0 2px 8px #00000066`,
        cursor: p.onPress ? "pointer" : "default",
      }}
    >
      <Text style={{ fontFamily: ds.ui, fontSize: Math.round(z() / 2), fontWeight: "600", color: done() ? palette.d : who() ? "#ffffff" : palette.ink }}>{text()}</Text>
    </View>
  );
}

/** Where a thread stands, in words: `src/cart.ts · line 40`, `shots/login.png · number 2`; `at` is where `threads.find` found it now. */
export function threadPlace(place: Place, at?: Found | null): string {
  if ("picture" in place && place.picture) {
    const { n, x, y } = (place as PicturePlace).picture;
    // No number before it is written.
    return `${place.file ?? place.label ?? "A picture"} · ${n ? `number ${n}` : `${x} % from the left, ${y} % from the top`}`;
  }
  if (!("file" in place)) return String((place as { label?: string }).label ?? "The whole work");
  const l = at?.lines ?? place.lines;
  const where = !l ? place.label : `${place.side === "old" ? "deleted " : ""}${l[0] === l[1] ? `line ${l[0]}` : `lines ${l[0]} to ${l[1]}`}`;
  return where ? `${place.file} · ${where}` : String(place.file);
}

const Face = (p: { of: MarkBy }) => (
  <View style={{ width: 24, height: 24, flexShrink: 0, alignItems: "center", justifyContent: "center", borderRadius: radius.pill, borderWidth: 1.5, borderColor: whoTone(p.of.tone) ?? palette.d, backgroundColor: `${whoTone(p.of.tone) ?? palette.d}38` }}>
    <Text style={{ fontSize: fs.tag, fontWeight: "600", color: palette.ink }}>{p.of.face}</Text>
  </View>
);

/** A long thread between the lines shows its newest; the card has them all. */
const NOTE_SHOWN = 5;
/** An agent's answer between the lines shows its start: a long one would push the diff out of the window. */
const NOTE_LINES = 6;
const NOTE_MAX = 400;
/**
 * A thread's words (`.th`), between the lines of a diff (a `DiffView` annotation), or floating beside a line when
 * `onClose` is given: who, when, the words (an agent's as plain text, its first lines between the lines of a diff, then **More**), what is still to send, what an agent says is done. Between the lines it folds to its circle, and a
 * resolved one starts folded. It never takes words: **Reply** and **Resolve…** call `onOpen` with where they stand, for
 * `threads.open(of.thread, at)`. `at` is what `threads.find` answered: a place that moved or changed says so.
 * Desktop only; a terminal draws the circle and the place.
 */
export function ThreadNote(p: { of: ThreadInfo; at?: Found | null; onOpen: (at: { x: number; y: number }) => void; onClose?: () => void }) {
  const unfolded = signal<boolean | undefined>(undefined);
  const shown = () => !!p.onClose || (unfolded() ?? p.of.state === "open");
  const where = () => threadPlace(p.of.place, p.at);
  if (!desktop) return <Text>{`(${p.of.comments}) ${where()}`}</Text>;
  const words = () => p.of.words ?? [];
  const said = () => {
    const from = "file" in p.of.place && p.of.place.lines ? p.of.place.lines[0] : 0;
    return !from || p.at === undefined ? "" : p.at === null ? "cannot find it now" : p.at.as === "moved" ? `moved from line ${from}` : p.at.as === "changed" ? "changed since" : "";
  };
  let foot: any;
  // Under the buttons: a press from the keyboard has no place of its own.
  const open = () =>
    void Promise.resolve(foot?.measure?.()).then(
      (m: any) => p.onOpen({ x: m?.pagePosition?.x ?? 0, y: (m?.pagePosition?.y ?? 0) + (m?.bounds?.size?.height ?? 0) }),
      () => p.onOpen({ x: 0, y: 0 }),
    );
  // Its words need no sending.
  const agent = (w: NonNullable<ThreadInfo["words"]>[number]) => w.by.kind === "agent";
  const start = (text: string) => (p.onClose ? text : text.split("\n").slice(0, NOTE_LINES).join("\n").slice(0, NOTE_MAX));
  const say = (w: NonNullable<ThreadInfo["words"]>[number], first: boolean) => (
    <View style={{ flexDirection: "row", gap: 10, padding: 12, borderTopWidth: first ? 0 : 1, borderColor: ds.hair }}>
      <Face of={w.by} />
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", gap: 4 }}>
        <View style={{ ...line(24), gap: 8 }}>
          <Text style={{ ...clamp(1), flexShrink: 1, minWidth: 0, fontWeight: "600", color: palette.ink }}>{w.by.label}</Text>
          {w.by.kind === "person" ? null : <Badge text={w.by.kind} tint="d" />}
          <View style={{ flexGrow: 1 }} />
          <Text style={{ flexShrink: 0, fontSize: fs.badge, color: palette.d }}>{clockText(w.at, Date.now())}</Text>
        </View>
        {/* No picture is loaded: a comment is words. */}
        {agent(w) ? <Text selectable style={{ fontSize: fs.body, lineHeight: 22, color: palette.ink }}>{start(w.text) === w.text ? w.text : `${start(w.text)}…`}</Text> : <Markdown markdown={w.text} selectable loadImage={() => Promise.resolve(undefined)} />}
        {agent(w) && start(w.text) !== w.text ? <View style={{ flexDirection: "row" }}><Button size="sm" kind="ghost" text="More" onPress={open} /></View> : null}
        {w.done ? <Text style={{ fontSize: fs.badge, color: palette.d }}>says it is done</Text> : null}
        {w.sent || agent(w) ? null : <View style={{ flexDirection: "row" }}>{p.of.state === "resolved" ? <Text style={{ fontSize: fs.badge, color: palette.d }}>not sent</Text> : <Badge text="to send" tint="at" />}</View>}
      </View>
    </View>
  );
  const list = () => {
    const all = words();
    const some = p.onClose ? all : all.slice(-NOTE_SHOWN);
    return (
      <View style={{ flexDirection: "column" }}>
        {all.length ? null : <Text style={{ padding: 12, color: palette.d }}>{comments(p.of.comments)}</Text>}
        {all.length > some.length ? <Text style={{ paddingTop: 10, paddingHorizontal: 12, fontSize: fs.badge, color: palette.d }}>{`${all.length - some.length} earlier`}</Text> : null}
        {some.map((w, i) => say(w, i === 0))}
      </View>
    );
  };
  const box = () => (
    <View
      style={{
        flexDirection: "column",
        overflow: "hidden",
        borderWidth: 1,
        borderColor: ds.hair2,
        borderRadius: 10,
        backgroundColor: ds.elev,
        fontFamily: ds.ui,
        fontSize: fs.meta,
        ...(p.onClose ? { width: 360, maxHeight: 520, boxShadow: ds.shadow } : { maxWidth: 460, marginTop: 6, marginRight: 14, marginBottom: 8, marginLeft: 92 }),
      }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, gap: 8, minHeight: 40, paddingLeft: 12, paddingRight: 8, borderBottomWidth: 1, borderColor: ds.hair }}>
        <ThreadMark of={p.of} />
        <View tooltip={tip(where())} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
          <Text style={{ ...clamp(1), fontWeight: "600", color: palette.ink }}>{where()}</Text>
          {said() ? <Text style={{ ...clamp(1), fontSize: fs.badge, color: palette.d }}>{said()}</Text> : null}
        </View>
        {p.onClose ? <Close onPress={p.onClose} /> : <IconButton icon="minus" size="sm" title="Fold" label="Fold the thread" onPress={() => unfolded.set(false)} />}
      </View>
      {p.onClose ? <Scroll style={{ flexShrink: 1 }}>{list()}</Scroll> : list()}
      <View ref={(v: any) => void (foot = v)} style={{ flexDirection: "row", flexShrink: 0, justifyContent: "flex-end", gap: 8, padding: 8, borderTopWidth: 1, borderColor: ds.hair }}>
        <Button size="sm" text={p.of.state === "open" ? "Reply" : "Open…"} onPress={open} />
        {p.of.state === "open" ? <Button size="sm" icon="check" text="Resolve…" onPress={open} /> : null}
      </View>
    </View>
  );
  return (
    <View style={{ flexDirection: "column" }}>
      {shown() ? (
        box()
      ) : (
        <View style={{ flexDirection: "row", marginVertical: 4, marginLeft: 92 }}>
          <ThreadMark of={p.of} onPress={() => unfolded.set(true)} />
        </View>
      )}
    </View>
  );
}

/**
 * Over a file or its diff: how many of its open threads (`of`) stand on no line of it now, their ids not in `found`.
 * So for a picture: those on an earlier one of that file. Nothing when each has its line, or was never on one. A press is `threads.open(undefined, at)`, the session's list.
 */
export function ThreadsLost(p: { of: ThreadInfo[]; found: string[]; onPress: (e?: any) => void }) {
  const n = () => p.of.filter((m) => m.state === "open" && "file" in m.place && (m.place.lines || "picture" in m.place) && !p.found.includes(m.thread)).length;
  const said = () => `${comments(n())} cannot be found here now`;
  return (
    <View style={{ flexDirection: "column", flexShrink: 0 }}>
      {!n() ? null : !desktop ? (
        <Text onPress={p.onPress} style={{ color: tone("d") }}>{said()}</Text>
      ) : (
        <View
          onPress={p.onPress}
          tooltip={tip("Show the session's comments")}
          focusVisibleStyle={focusRing()}
          hoverStyle={{ backgroundColor: ds.hover }}
          style={{ ...line(28), gap: 8, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair, cursor: "pointer" }}
        >
          <Icon name="feedback" size={14} color={palette.d} />
          <Text style={{ ...clamp(1), minWidth: 0, fontSize: fs.meta, color: palette.d2 }}>{said()}</Text>
        </View>
      )}
    </View>
  );
}

// ── A diff that keeps its place ────────────────────────────────────────────

/** A change of a diff: the old text's line (from 0) it starts at, how many old lines it takes, and the top of its rows in points. */
export type ChangeAt = { old: number; lines: number; top: number };
/**
 * Where to scroll a diff whose texts changed, scrolled to `y` over the changes `was`: the last change that starts at or
 * above `y` is the one being read, and it (or the one that holds its old line now, or the nearest) goes back to the same
 * height. An old line is the one number an agent's save leaves as it was. With none above, or none left, `y`. The change that
 * was under `y` never ends over it: unfolded lines, read far under a change, are folded again by new texts.
 */
export function stayAt(y: number, was: ChangeAt[], now: ChangeAt[]): number {
  const n = was.filter((c) => c.top <= y).length;
  const [read, under] = [was[n - 1], was[n]] as (ChangeAt | undefined)[];
  const away = (c: ChangeAt, line: number) => Math.max(c.old - line, line - c.old - c.lines, 0);
  const near = read && now.length ? now.reduce((a, b) => (away(b, read.old) < away(a, read.old) ? b : a)) : undefined;
  const at = read && near ? near.top + y - read.top : y;
  const last = under && now.find((c) => away(c, under.old) === 0 && c.top > (near?.top ?? -1));
  return Math.max(0, Math.min(at, last?.top ?? at));
}
/** A DiffView's `hunks()`, in their order, and `hunkBounds()` as changes. It counts a `patch`'s lines through its hunks: the file's are in their `@@`. */
export function changesAt(hunks: { index: number; oldStart: number; oldLines: number }[], boxes: { index: number; bounds: { origin: { y: number } } }[], patch?: string): ChangeAt[] {
  let n = 0;
  const starts = [...(patch ?? "").matchAll(/(?:^|\n)@@ -(\d+)(?:,(\d+))? /g)].map((m) => {
    const at = { from: n, line: Number(m[1]) - 1 };
    n += Number(m[2] ?? 1);
    return at;
  });
  let i = 0;
  const old = (line: number) => {
    while (i + 1 < starts.length && starts[i + 1].from <= line) i++;
    return starts.length ? starts[i].line + line - starts[i].from : line;
  };
  const top = new Map(boxes.map((b) => [b.index, b.bounds.origin.y]));
  return hunks.flatMap((h) => (top.has(h.index) ? [{ old: old(h.oldStart), lines: h.oldLines, top: top.get(h.index)! }] : []));
}

/**
 * A pane that holds a `List` and shows only while `on`: made once and hidden, never taken out of the tree. It works
 * around nsh 0.6.1 (content culling, `nsh-core` `core/cull.rs`): the rows of a list out of sight are made over its next
 * frames, and those that still wait when the list leaves the tree are dropped for good, so they are blank once scrolled
 * to. Hidden, the list has no height and makes no rows. Take it out once nsh makes them when the list comes back.
 */
export const Kept = (p: Kids & { on: boolean; style?: any }) => <View style={{ ...(p.style ?? {}), display: p.on ? "flex" : "none" }}>{p.children}</View>;

/**
 * nsh's `DiffView`, every prop and `ref` as its own, for texts that change while they are read: the change at the top of
 * the view stays at its height when `oldValue`, `newValue` or `patch` change (`stayAt`). nsh alone keeps the distance
 * from the top, so a line added above moves what is read. Make one per file: with another file's texts there is no place to keep.
 * It is as tall as its box however few its lines: nsh ends a diff, and the bar that scrolls it sideways, under the last one.
 */
export function DiffStay(p: { [k: string]: any }) {
  // With them, what is made for them: colours (the old lines may be too long for it), and what is drawn between the lines,
  // whose numbers are the new texts': over the old ones it would stand elsewhere while the place is measured.
  type Texts = { oldValue?: string; newValue?: string; patch?: string; language?: string; annotations?: unknown };
  const asked = (): Texts => ({ oldValue: p.oldValue, newValue: p.newValue, patch: p.patch, language: p.language, annotations: p.annotations });
  const drawn = signal(untracked(asked));
  // Set once it answers: nsh may make this twice and keep one, and the other's ref never does.
  let dv: any;
  /** Nothing when the diff does not answer: the new texts are drawn all the same. */
  const soon = <T,>(answer: Promise<T>) => Promise.race([answer.catch(() => undefined), new Promise<undefined>((r) => setTimeout(() => r(undefined), 200))]);
  const place = () => soon(Promise.all([dv.scrollOffset(), dv.hunks(), dv.hunkBounds()]).then(([at, hunks, boxes]) => ({ y: at.y as number, changes: changesAt(hunks, boxes, untracked(drawn).patch) })));
  const same = (a: Texts, b: Texts) => a.oldValue === b.oldValue && a.newValue === b.newValue && a.patch === b.patch && a.language === b.language;
  let turn = 0;
  /** The last ones asked for. New annotations alone join them and never end the turn that is keeping the place. */
  let last = untracked(drawn);
  const follow = async (next: Texts) => {
    const joins = same(next, last);
    last = next;
    const mine = joins ? turn : ++turn;
    if (same(next, untracked(drawn))) return void drawn.set(next);
    if (joins) return;
    const was = dv && (await place());
    if (mine !== turn) return;
    drawn.set(last);
    if (!was) return;
    // At once, then again when what the app draws between the lines has its height, unless the person scrolled meanwhile.
    let put: number | undefined;
    for (const ms of [0, 50]) {
      if (ms) await new Promise<void>((r) => setTimeout(r, ms));
      const now = await place();
      if (mine !== turn || !now || (put !== undefined && Math.abs(now.y - put) > 1)) return;
      dv.setScrollOffset({ x: 0, y: stayAt(was.y, was.changes, now.changes) });
      put = (await soon(dv.scrollOffset() as Promise<{ y: number }>))?.y;
    }
  };
  effect(() => {
    const next = asked();
    untracked(() => void follow(next));
  });
  cleanup(() => void turn++);
  const tall = signal(0);
  return (
    <DiffView
      {...p}
      onLayout={(e: any) => {
        tall.set(Math.floor(e?.bounds?.size?.height ?? 0));
        p.onLayout?.(e);
      }}
      // The gutter on what is behind the diff: nsh paints it the window's own colour, a white or black column here.
      styles={{ ...p.styles, side: { minHeight: tall(), ...p.styles?.side }, gutter: { backgroundColor: "transparent", ...p.styles?.gutter } }}
      ref={(r: any) => {
        void r?.scrollOffset?.().then(() => (dv = r), () => {});
        p.ref?.(r);
      }}
      oldValue={drawn().oldValue}
      newValue={drawn().newValue}
      patch={drawn().patch}
      language={drawn().language}
      annotations={drawn().annotations}
    />
  );
}

/**
 * A launcher's chip (the board's agent rows: `✳ Claude Code`): its glyph in its colour on a square of that colour
 * (16% fill, 36% ring); `size` in points (18). nsh/base keeps `Avatar`. A terminal draws the glyph in the colour.
 * `brand` (the launcher's id) draws its real mark on the desktop instead (`BRAND_PATHS`; `orrery`: the `Logo`), in
 * the brand's colour or the ink (`dim`: the dimmed ink, not installed or not running); `label` is what it is called.
 */
export function AgentIcon(p: { glyph: string; color?: string; size?: number; brand?: string; dim?: boolean; label?: string }) {
  const c = () => (p.color && /^#[0-9a-fA-F]{6}$/.test(p.color) ? p.color : palette.d);
  if (desktop) {
    const s = () => p.size ?? 18;
    const mark = () =>
      p.brand === "orrery" ? (
        <Logo size={Math.round(s() * 0.78)} />
      ) : p.brand && BRAND_PATHS[p.brand] ? (
        <BrandMark brand={p.brand} size={Math.round(s() * 0.72)} color={BRAND_INK[p.brand] ?? (p.dim ? palette.d : palette.ink)} />
      ) : ICON_PATHS[p.glyph] ? (
        <Icon name={p.glyph} size={Math.round(s() * 0.62)} color={c()} />
      ) : (
        <Text style={{ fontSize: Math.round(s() * 0.62), color: c() }}>{p.glyph}</Text>
      );
    return (
      <View accessibilityLabel={p.label} style={{ width: s(), height: s(), flexShrink: 0, alignItems: "center", justifyContent: "center", borderRadius: radius.xs, borderWidth: 1, borderColor: `${c()}5c`, backgroundColor: `${c()}29` }}>
        {mark()}
      </View>
    );
  }
  return <Text style={{ color: colourOn() ? c() : undefined }}>{(ICONS as Record<string, string>)[p.glyph] ?? p.glyph}</Text>;
}
