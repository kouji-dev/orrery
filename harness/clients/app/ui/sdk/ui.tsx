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
import { Canvas, cleanup, host, keymap, Scroll, signal, Text, View } from "nsh";
import { Input, Popover, Tree as NshTree } from "nsh/base";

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
/** The desktop form's tokens (design/ds/orrery, theme graphite) that the cell form has no use for. */
export const ds = {
  // shortcut: Inter and JetBrains Mono are not shipped, so the system's fonts draw; bundle them with the installer.
  ui: 'Inter, "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif', // --font-ui
  mono: '"JetBrains Mono", "Cascadia Mono", Consolas, ui-monospace, monospace', // --font-mono
  bg: "#121315", // --bg
  tabHover: "#1b1c1e", // a top-bar tab under the pointer: a step over --bg
  priHover: "#bd94fa", // a primary fill under the pointer
  erHover: "#e67f8b", // a danger fill under the pointer
  onRing: "#a855f773", // --accent at 45%: a chip that is on
  scrim: "#04050994", // --scrim: under a dialog
  scrimDim: "#00000080", // under the palette and Go to
  scrimPane: "#00000088", // under a pane opened over the body
  shadow: "0 8px 24px -10px #000000a6", // --shadow: menus, tooltips, dialogs
  shadowLg: "0 16px 48px #000000a0", // the palette and Go to
  knob: "0 1px 3px #00000059", // --shadow-knob
  panel: "#17181a", // --panel
  well: "#0d0e10", // --well
  hair: "#353739", // --hair
  hair2: "#444548", // --hair-2
  hover: "#2b2c30", // a step over --panel-3, for a filled control under the pointer
  elev: "#2c2d30", // --elev: menus, tooltips
  elevHover: "#37393d", // --elev-hover
  ind: "#a855f7", // --accent: the selected tab's line, a focused field's border
  ring: "#a855f729", // --ui-ring: the accent at 16%
  onSolid: "#ffffff", // --on-solid: text on a danger fill
};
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
  erHover: "#cc4d4a",
  onRing: "#8d4dcc73",
  scrim: "#1e1e1e57",
  scrimDim: "#1e1e1e57",
  scrimPane: "#1e1e1e57",
  shadow: "0 6px 18px -10px #00000047",
  shadowLg: "0 16px 48px #00000040",
  panel: "#e8e8e8",
  well: "#e9e9e9",
  hair: "#d1d1d1",
  hair2: "#bababa",
  hover: "#dadada",
  elev: "#f7f7f7",
  elevHover: "#e9e9e9",
  ind: "#8d4dcc",
  ring: "#8d4dcc29",
};
const LIGHT: typeof palette = {
  term: "#f2f2f2",
  bar: "#f2f2f2",
  chip: "#e4e4e4",
  ink: "#3b3b3b",
  d2: "#515151",
  d: "#6e6e6e",
  dd: "#8c8c8c",
  ac: "#8d4dcc",
  pri: "#752cb3",
  onPri: "#ffffff",
  lv: "#00788b",
  ok: "#1e7d3e",
  at: "#996100",
  er: "#bf4240",
  ch: "#1c6dc8",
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
  ? { color: palette.ink, backgroundColor: ds.bg, fontFamily: ds.ui, fontSize: 14 }
  : inWindow
  ? { color: palette.ink, backgroundColor: palette.term, ...(font ? { fontFamily: font.family, fontSize: font.size } : {}), lineHeight: CH }
  : {};
/** What the ADE mounts for a view: the view itself in a terminal, the view in the window's text style in a window. */
export const rooted = (C: any) => (inWindow ? () => <View style={{ flexGrow: 1, ...windowText }}>{<C />}</View> : C);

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
        focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }}
        style={{
          ...line(sz().h),
          justifyContent: "center",
          gap: sz().gap,
          paddingHorizontal: label() ? sz().px : 0,
          width: label() ? undefined : sz().h,
          borderRadius: 5,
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

/** The tooltip's box (`.o-tip`): small text on the raised surface. */
const tipBody = (text: string) => (
  <View style={{ maxWidth: 280, paddingVertical: 4, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
    <Text style={{ fontFamily: ds.ui, fontSize: 12, color: palette.ink }}>{text}</Text>
  </View>
);

/**
 * A one-icon button (`.o-btn--icon`): `icon` is a name in `ICONS` (drawn as a vector on the desktop) or any one
 * glyph (`⋯`). `title` is its tooltip on the desktop; `active` draws it pressed (a toggle that is on). `Close` is its ✕.
 */
export function IconButton(p: { icon: string; tone?: Token; title?: string; active?: boolean; size?: number; onPress?: () => void }) {
  if (desktop) {
    const h = hovering();
    const box = () => p.size ?? 28;
    const ink = () => (p.active ? palette.ac : h.on() ? palette.ink : (tone(p.tone ?? "d") ?? palette.d));
    return (
      <View
        onPress={p.onPress}
        onMouseEnter={h.enter}
        onMouseLeave={h.leave}
        tooltip={p.title ? tipBody(p.title) : undefined}
        focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }}
        style={{
          ...line(box()),
          width: box(),
          justifyContent: "center",
          borderRadius: 5,
          borderWidth: 1,
          borderColor: p.active ? ds.hair2 : "transparent",
          backgroundColor: p.active || h.on() ? palette.chip : "transparent",
          cursor: "pointer",
        }}
      >
        <Icon name={p.icon} size={14} color={ink()} />
      </View>
    );
  }
  return (
    <Text onPress={p.onPress} style={{ color: tone(p.tone ?? "d") }}>
      {`${p.icon} `}
    </Text>
  );
}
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
// The ADE's names for the board's drawings.
const ALIAS: Record<string, string> = {
  close: "x", reload: "refresh", feedback: "chat", extensions: "puzzle", machines: "server", sidebar: "panel-left",
  warning: "alert", "git-pull-request": "pr", pull: "stage",
};
/** The vector drawing of an icon name (a 24-unit SVG path), if the desktop has one. */
export const ICON_PATHS: Record<string, string> = { ...KIT, ...Object.fromEntries(Object.entries(ALIAS).map(([k, v]) => [k, KIT[v]])) };
// nsh's Path2D (parsed natively once per name; the loose nsh types do not declare it).
const Path2D = (nshAll as any).Path2D as new (d: string) => unknown;
const parsed = new Map<string, unknown>();
const path2d = (name: string) => {
  let p = parsed.get(name);
  if (!p) parsed.set(name, (p = new Path2D(ICON_PATHS[name])));
  return p;
};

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

/** A Modal is being drawn: the first Field in it takes the focus. */
let focusFirstField = false;
/**
 * A modal over the screen (nsh keeps the name `Dialog` for its own): a title, its content, and a row of buttons (`footer`). `esc` and a press outside
 * call `onClose`. On the desktop it is centred over a dimmed window; in a terminal it is a bordered panel.
 */
export function Modal(p: Kids & { title: string; width?: number; onClose?: () => void; footer?: any }) {
  if (desktop) {
    // `when: "always"`: esc closes it while one of its fields is being edited, too.
    cleanup(keymap.bind({ escape: () => p.onClose?.() }, { when: "always" }));
    focusFirstField = true;
    const out = (
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, alignItems: "center", justifyContent: "center", padding: 16, backgroundColor: ds.scrim }} onPress={p.onClose}>
        <View
          onPress={() => {}}
          style={{ width: p.width ?? 520, maxWidth: "100%", maxHeight: "90%", backgroundColor: ds.panel, borderWidth: 1, borderColor: ds.hair2, borderRadius: 15, flexDirection: "column", overflow: "hidden", boxShadow: ds.shadow }}
        >
          <View style={{ ...line(48), gap: 9, paddingHorizontal: 18, borderBottomWidth: 1, borderColor: ds.hair }}>
            <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, fontWeight: "600", fontSize: 16, color: palette.ink }}>{p.title}</Text>
            <Close onPress={p.onClose} />
          </View>
          {/* A long body scrolls inside the dialog; the title and the buttons stay. */}
          <Scroll style={{ flexShrink: 1, minHeight: 0 }}>
            <View style={{ paddingVertical: 14, paddingHorizontal: 18, gap: 14 }}>{p.children}</View>
          </Scroll>
          {p.footer ? <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, justifyContent: "flex-end", gap: 8, paddingTop: 12, paddingBottom: 18, paddingHorizontal: 18, borderTopWidth: 1, borderColor: ds.hair }}>{p.footer}</View> : null}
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
      <View style={{ ...line(18), minWidth: 18, justifyContent: "center", paddingHorizontal: 5, borderRadius: 4, borderWidth: 1, borderBottomWidth: 2, borderColor: ds.hair2, backgroundColor: palette.bar }}>
        <Text style={{ fontFamily: ds.mono, fontSize: 11, fontWeight: "500", color: palette.d2 }}>{p.k ?? textOf(p)}</Text>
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
      <View style={{ ...line(18), minWidth: 18, justifyContent: "center", paddingHorizontal: 6, borderRadius: 9, backgroundColor: bg() }}>
        <Text style={{ ...clamp(1), fontSize: 12, fontWeight: "500", color: fg() }}>{p.text}</Text>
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
        // .o-chip; selected: --ui-line border on --ui-sel, the ink.
        style={{ ...line(22), paddingHorizontal: 8, borderRadius: 11, borderWidth: 1, borderColor: p.on ? ds.onRing : ds.hair, backgroundColor: p.on ? palette.bgAc : palette.bar, cursor: p.onPress ? "pointer" : "default" }}
      >
        <Text style={{ ...clamp(1), fontSize: 12, color: p.on ? palette.ink : palette.d2, fontWeight: p.on ? "500" : "400" }}>{p.text}</Text>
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
export function Tab(p: { title: string; on?: boolean; glyph?: string; glyphTone?: Token; onPress?: () => void; onClose?: () => void }) {
  const bg = () => (p.on ? tone("sel") : undefined);
  if (desktop) {
    const h = hovering();
    return (
      <View onPress={p.onPress} onMouseEnter={h.enter} onMouseLeave={h.leave} style={{ ...line(34), gap: 6, paddingHorizontal: 10, cursor: "pointer" }}>
        {p.glyph ? <Icon name={p.glyph} size={14} color={tone(p.glyphTone ?? "d")} /> : null}
        <Text style={{ ...clamp(1), fontSize: 14, color: p.on || h.on() ? palette.ink : palette.d, fontWeight: p.on ? "500" : "400" }}>{p.title}</Text>
        {p.onClose ? (
          <View onPress={p.onClose} hoverStyle={{ backgroundColor: palette.chip }} style={{ ...line(16), width: 16, justifyContent: "center", borderRadius: 4, opacity: p.on || h.on() ? 1 : 0.6 }}>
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
      {p.onClose ? <Text onPress={p.onClose} style={{ color: tone(p.on ? "d" : "dd"), backgroundColor: bg() }}>{"✕ "}</Text> : null}
    </Text>
  );
}

/** A segmented choice (`Tree | Flat`): the chosen one in the accent, bold; `[Tree]` without colour. */
export function Toggle(p: { options: string[]; value: string; onChange?: (value: string) => void }) {
  if (desktop)
    return (
      <View style={{ flexDirection: "row", flexShrink: 0, padding: 2, gap: 2, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
        {(p.options ?? []).map((o) => (
          <View
            onPress={() => p.onChange?.(o)}
            hoverStyle={{ backgroundColor: palette.chip }}
            // .o-seg__opt; the chosen one raised: --panel-3 in a --hair-2 ring.
            style={{ ...line(22), justifyContent: "center", paddingHorizontal: 10, borderRadius: 5, borderWidth: 1, borderColor: o === p.value ? ds.hair2 : "transparent", backgroundColor: o === p.value ? palette.chip : "transparent", cursor: "pointer" }}
          >
            <Text style={{ fontSize: 12, color: o === p.value ? palette.ink : palette.d }}>{o}</Text>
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
        style={{
          ...line(28),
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
        {p.note ? <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1000, fontSize: 13, color: palette.d }}>{p.note}</Text> : null}
        {spans() ? (
          <Text style={{ ...clamp(1), fontFamily: ds.mono, fontSize: 12 }}>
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
          <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, fontSize: 12, fontWeight: "600", color: palette.d }}>{p.title}</Text>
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
    return <Text style={{ width: 14, textAlign: "center", fontFamily: ds.mono, fontSize: 12, fontWeight: "600", color: p.mark ? tone(MARK_TONE[p.mark]) : undefined }}>{p.mark}</Text>;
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
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, gap: 10, paddingHorizontal: 12, paddingVertical: 10, borderRadius: 8, borderWidth: 1, borderColor: `${c()}66`, backgroundColor: `${c()}1a` }}>
        <Icon name={d()[0]} size={16} color={c()} />
        <Text style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 13, color: palette.ink }}>{textOf(p)}</Text>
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
  if (desktop) {
    const first = focusFirstField;
    focusFirstField = false;
    // .o-field / .o-label / .o-input: an uppercase label, the field on --panel-2; focus turns its border the accent.
    return (
      <View style={{ flexDirection: "column", gap: 6 }}>
        {p.label ? <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>{String(p.label).toUpperCase()}</Text> : null}
        <Input
          autoFocus={first || undefined}
          {...p}
          hoverStyle={{ borderColor: ds.hair2 }}
          focusStyle={{ borderColor: ds.ind, boxShadow: `0 0 0 3px ${ds.ring}` }}
          style={{ height: 28, paddingHorizontal: 10, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, color: palette.ink, fontSize: 14, placeholderColor: palette.dd, ...(p.style ?? {}) }}
        />
      </View>
    );
  }
  return (
    <View style={{ flexDirection: "column" }}>
      {p.label ? <Muted>{` ${p.label}`}</Muted> : null}
      {/* The placeholder muted (`--ink-3`): in the ink it read as text already typed. */}
      <Input {...p} style={{ placeholderColor: tone("d"), ...(p.style ?? {}) }} />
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
export function Tree(p: { items: unknown[]; expanded?: string[]; mark?: (e: TreeEntry) => Mark; renderItem?: (e: TreeEntry) => any; [k: string]: any }) {
  if (p.renderItem) return <NshTree {...p} />;
  const open = (id: string) => (p.expanded ?? []).includes(id);
  const DeskRow = (r: { e: TreeEntry }) => (
    // .o-tree__row: 21 high (--tree-row-h), 14 a level, a 12-point chevron in --ink-4.
    <View hoverStyle={{ backgroundColor: palette.chip }} style={{ ...line(21), gap: 6, paddingLeft: 10 + 14 * r.e.depth, paddingRight: 10, cursor: "pointer" }}>
      {r.e.folder ? <Icon name={open(r.e.id) ? "chevron-down" : "chevron-right"} size={12} color={palette.dd} /> : <View style={{ width: 12, flexShrink: 0 }} />}
      <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, fontSize: 14, color: r.e.disabled ? palette.dd : palette.d2 }}>{r.e.label}</Text>
      <StatusMark mark={p.mark?.(r.e) ?? ""} />
    </View>
  );
  if (desktop) return <NshTree {...p} renderItem={(e: TreeEntry) => <DeskRow e={e} />} />;
  const TreeRow = (r: { e: TreeEntry }) => (
    <View style={{ flexDirection: "row" }}>
      <Text>{"  ".repeat(r.e.depth) + (r.e.folder ? ((p.expanded ?? []).includes(r.e.id) ? "▾ " : "▸ ") : "  ")}</Text>
      <Text style={{ flexGrow: 1, color: r.e.disabled ? tone("dd") : undefined }}>{r.e.label}</Text>
      <StatusMark mark={p.mark?.(r.e) ?? ""} />
    </View>
  );
  return <NshTree {...p} renderItem={(e: TreeEntry) => <TreeRow e={e} />} />;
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

/**
 * A menu's box (`.o-menu`): the raised surface of a context menu or a dropdown. It only draws: put it in nsh's
 * `Popover` or `ContextMenu`, or place it with `style` (`position: "absolute"`). `width` is points on the
 * desktop (200 at least), cells in a terminal.
 */
export function MenuList(p: Kids & { width?: number; style?: any }) {
  if (desktop)
    return (
      <View
        style={{ flexDirection: "column", minWidth: p.width ?? 200, padding: 4, backgroundColor: ds.elev, borderWidth: 1, borderColor: ds.hair2, borderRadius: 8, boxShadow: ds.shadow, ...(p.style ?? {}) }}
      >
        {p.children}
      </View>
    );
  return <View style={{ flexDirection: "column", borderWidth: 1, borderColor: tone("dd"), backgroundColor: tone("bar"), width: p.width ? p.width * CW : undefined, ...(p.style ?? {}) }}>{p.children}</View>;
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
        style={{ ...line(28), gap: 8, paddingHorizontal: 8, borderRadius: 5, backgroundColor: h.on() && !p.disabled ? ds.elevHover : "transparent", opacity: p.disabled ? 0.45 : 1, cursor: p.disabled ? "default" : "pointer" }}
      >
        {p.icon ? <Icon name={p.icon} size={14} color={p.danger ? palette.er : h.on() ? palette.ink : palette.d} /> : <View style={{ width: 14, flexShrink: 0 }} />}
        <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, fontSize: 14, color: p.danger ? palette.er : palette.ink }}>{p.text}</Text>
        {p.keys ? <Text style={{ paddingLeft: 16, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{p.keys}</Text> : null}
        {p.checked ? <Icon name="check" size={14} color={palette.ac} /> : null}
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

/** A hint shown while the pointer rests on `children` (`.o-tip`), on the desktop; a terminal shows the children only. */
export function Tip(p: Kids & { text: string }) {
  if (desktop) return <View tooltip={tipBody(p.text)}>{p.children}</View>;
  return <View>{p.children}</View>;
}

// ── Choices ─────────────────────────────────────────────────────────────────────────────────────────────────

export type PickOption = string | { value: string; label?: string; icon?: IconName | string };
const optValue = (o: PickOption) => (typeof o === "string" ? o : o.value);
const optLabel = (o: PickOption) => (typeof o === "string" ? o : (o.label ?? o.value));
/**
 * A dropdown (`.o-select`; nsh keeps `Select`): the chosen option and a chevron; a press lists the options under
 * it. A terminal draws ` value ▾ ` and a press moves to the next option. `width` is in cells (`CW` points each).
 * `onOpenChange` hears the list open and close (the desktop shell hides its views' windows while it is open).
 */
export function Pick(p: { options: PickOption[]; value: string; onChange?: (value: string) => void; placeholder?: string; width?: number; disabled?: boolean; onOpenChange?: (open: boolean) => void }) {
  const current = () => (p.options ?? []).find((o) => optValue(o) === p.value);
  const shown = () => (current() ? optLabel(current()!) : (p.placeholder ?? ""));
  if (desktop) {
    const open = signal(false);
    const set = (o: boolean) => {
      if (p.disabled && o) return;
      open.set(o);
      p.onOpenChange?.(o);
    };
    const choose = (v: string) => {
      set(false);
      if (v !== p.value) p.onChange?.(v);
    };
    return (
      <Popover
        open={open()}
        onOpenChange={(o: any) => set(typeof o === "boolean" ? o : !!o?.open)}
        placement="bottom"
        align="start"
        offset={4}
        trigger={
          <View
            hoverStyle={{ borderColor: ds.hair2 }}
            style={{
              ...line(28),
              gap: 8,
              width: p.width ? p.width * CW : undefined,
              paddingLeft: 10,
              paddingRight: 8,
              borderRadius: 5,
              borderWidth: 1,
              borderColor: open() ? ds.ind : ds.hair,
              backgroundColor: palette.bar,
              opacity: p.disabled ? 0.5 : 1,
              cursor: p.disabled ? "default" : "pointer",
            }}
          >
            <Text style={{ ...clamp(1), flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 14, color: current() ? palette.ink : palette.dd }}>{shown()}</Text>
            <Icon name="chevron-down" size={14} color={palette.d} />
          </View>
        }
      >
        <MenuList width={p.width ? p.width * CW : 160}>
          {(p.options ?? []).map((o) => (
            <MenuRow text={optLabel(o)} icon={typeof o === "string" ? undefined : o.icon} checked={optValue(o) === p.value} onPress={() => choose(optValue(o))} />
          ))}
        </MenuList>
      </Popover>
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
      <View onPress={flip} focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }} style={{ ...line(22), gap: 8, opacity: p.disabled ? 0.45 : 1, cursor: p.disabled ? "default" : "pointer" }}>
        <View style={{ width: 34, height: 19, flexShrink: 0, borderRadius: 10, borderWidth: 1, borderColor: p.on ? palette.pri : ds.hair2, backgroundColor: p.on ? palette.pri : palette.chip }}>
          <View style={{ position: "absolute", top: 1, left: p.on ? 16 : 1, width: 15, height: 15, borderRadius: 8, backgroundColor: p.on ? palette.onPri : palette.d, boxShadow: ds.knob }} />
        </View>
        {p.label ? <Text style={{ fontSize: 14, color: palette.ink }}>{p.label}</Text> : null}
      </View>
    );
  return (
    <Text onPress={flip} style={{ ...clamp(1) }}>
      <Text style={{ color: p.disabled ? tone("dd") : p.on ? tone("ac") : tone("d"), fontWeight: p.on ? "700" : "400" }}>{p.on ? "[on] " : "[off]"}</Text>
      {p.label ? <Text style={{ color: p.disabled ? tone("dd") : undefined }}>{` ${p.label}`}</Text> : null}
    </Text>
  );
}

/** A checkbox (`.o-check`; nsh keeps `Checkbox`), its label after it; `mixed` is some of a group. A terminal draws `[✓]`. */
export function Check(p: { checked: boolean; mixed?: boolean; label?: string; onChange?: (checked: boolean) => void; disabled?: boolean }) {
  const flip = () => (p.disabled ? undefined : p.onChange?.(!p.checked));
  if (desktop) {
    const filled = () => p.checked || !!p.mixed;
    return (
      <View onPress={flip} focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }} style={{ ...line(22), gap: 8, opacity: p.disabled ? 0.45 : 1, cursor: p.disabled ? "default" : "pointer" }}>
        <View
          hoverStyle={{ borderColor: filled() ? palette.pri : palette.dd }}
          style={{ width: 16, height: 16, flexShrink: 0, alignItems: "center", justifyContent: "center", borderRadius: 4, borderWidth: 1, borderColor: filled() ? palette.pri : ds.hair2, backgroundColor: filled() ? palette.pri : palette.bar }}
        >
          {filled() ? <Icon name={p.checked ? "check" : "minus"} size={12} color={palette.onPri} /> : null}
        </View>
        {p.label ? <Text style={{ fontSize: 14, color: palette.ink }}>{p.label}</Text> : null}
      </View>
    );
  }
  return (
    <Text onPress={flip} style={{ ...clamp(1) }}>
      <Text style={{ color: p.disabled ? tone("dd") : p.checked || p.mixed ? tone("ac") : tone("d") }}>{p.checked ? "[✓]" : p.mixed ? "[-]" : "[ ]"}</Text>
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
}
/**
 * A table (`.o-table`; nsh keeps `Table`): a header, then a row per item; a cell is the row's value at the
 * column's key (text, a number, or an element). `sortable`: pressing a header sorts by it, again reverses it.
 * `onPress` hears a row; `empty` is the line shown with no rows.
 */
export function TableView(p: { columns: TableColumn[]; rows: Record<string, any>[]; sortable?: boolean; onPress?: (row: Record<string, any>, index: number) => void; empty?: string }) {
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
              <Text style={{ ...clamp(1), fontSize: 13, fontWeight: "500", color: sort()?.key === c.key ? palette.ink : palette.d }}>{c.title + arrow(c.key)}</Text>
            </View>
          ))}
        </View>
        {rows().length === 0 && p.empty ? <Text style={{ paddingVertical: 8, paddingHorizontal: 12, fontSize: 13, color: palette.d }}>{p.empty}</Text> : null}
        {rows().map((r, i) => (
          <View
            onPress={p.onPress ? () => p.onPress!(r, i) : undefined}
            hoverStyle={{ backgroundColor: palette.chip }}
            style={{ flexDirection: "row", flexShrink: 0, borderTopWidth: i ? 1 : 0, borderColor: ds.hair, cursor: p.onPress ? "pointer" : "default" }}
          >
            {(p.columns ?? []).map((c) => (
              <View style={{ ...cellBox(c), paddingVertical: 6, paddingHorizontal: 12, alignItems: c.align === "right" ? "flex-end" : "flex-start" }}>
                {shown(r[c.key]) != null ? (
                  <Text style={{ ...clamp(1), fontSize: 13, color: palette.d2, fontFamily: c.mono ? ds.mono : undefined }}>{shown(r[c.key])}</Text>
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
 */
export function Empty(p: { text: string; icon?: IconName | string; body?: string; action?: any }) {
  if (desktop)
    return (
      <View style={{ flexDirection: "column", alignItems: "center", justifyContent: "center", gap: 8, paddingVertical: 16, paddingHorizontal: 8 }}>
        <View style={{ width: 40, height: 40, alignItems: "center", justifyContent: "center", marginBottom: 4, borderRadius: 12, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
          <Icon name={p.icon ?? "box"} size={16} color={palette.d} />
        </View>
        <Text style={{ fontSize: 14, fontWeight: "500", color: palette.ink, textAlign: "center" }}>{p.text}</Text>
        {p.body ? <Text style={{ maxWidth: 360, fontSize: 13, color: palette.d, textAlign: "center" }}>{p.body}</Text> : null}
        {p.action ? <View style={{ flexDirection: "row", gap: 8, marginTop: 8 }}>{p.action}</View> : null}
      </View>
    );
  return (
    <View style={{ flexDirection: "column" }}>
      <Text style={{ ...clamp(1), color: tone("d") }}>{` ○ ${p.text}`}</Text>
      {p.body ? <Text style={{ color: tone("dd") }}>{`   ${p.body}`}</Text> : null}
      {p.action ? <View style={{ ...row, paddingLeft: 3 * CW }}>{p.action}</View> : null}
    </View>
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
        {p.text ? <Text style={{ fontSize: 13, color: palette.d }}>{p.text}</Text> : null}
        {Array.from({ length: Math.max(0, p.rows ?? 2) }, (_, i) => (
          <View style={{ flexDirection: "row", gap: 10 }}>
            <View style={{ width: [140, 90, 120][i % 3], height: 11, borderRadius: 5, backgroundColor: palette.bar }} />
            <View style={{ width: [64, 120, 48][i % 3], height: 11, borderRadius: 5, backgroundColor: palette.bar }} />
          </View>
        ))}
      </View>
    );
  return <Text style={{ ...clamp(1), color: tone("d") }}>{` … ${p.text ?? "Loading"}`}</Text>;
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
          focusStyle={{ borderColor: ds.ind, boxShadow: `0 0 0 3px ${ds.ring}` }}
          style={{ flexGrow: 1, height: 28, paddingLeft: 32, paddingRight: 10, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, color: palette.ink, fontSize: 14, placeholderColor: palette.dd, ...(p.style ?? {}) }}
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

/**
 * A launcher's chip (the board's agent rows: `✳ Claude Code`): its glyph in its colour on a square of that colour
 * (16% fill, 36% ring); `size` in points (18). nsh/base keeps `Avatar`. A terminal draws the glyph in the colour.
 */
export function AgentIcon(p: { glyph: string; color?: string; size?: number }) {
  const c = () => (p.color && /^#[0-9a-fA-F]{6}$/.test(p.color) ? p.color : palette.d);
  if (desktop) {
    const s = () => p.size ?? 18;
    return (
      <View style={{ width: s(), height: s(), flexShrink: 0, alignItems: "center", justifyContent: "center", borderRadius: 4, borderWidth: 1, borderColor: `${c()}5c`, backgroundColor: `${c()}29` }}>
        {ICON_PATHS[p.glyph] ? <Icon name={p.glyph} size={Math.round(s() * 0.62)} color={c()} /> : <Text style={{ fontSize: Math.round(s() * 0.62), color: c() }}>{p.glyph}</Text>}
      </View>
    );
  }
  return <Text style={{ color: colourOn() ? c() : undefined }}>{(ICONS as Record<string, string>)[p.glyph] ?? p.glyph}</Text>;
}
