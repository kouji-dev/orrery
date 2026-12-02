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
import { host, signal, Text, View } from "nsh";
import { Input, Tree as NshTree } from "nsh/base";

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

// In a window nothing sets the text's colour or font as a terminal does: the board's ink on its background, in
// a monospace font one cell wide and one cell tall, so the cell layout holds. A terminal keeps its own.
const font = ((host as any).params ?? {}).font as { family: string; size: number } | undefined;
/** The shell's root style, and every view's (`rooted`), in a window; nothing in a terminal. */
export const windowText = inWindow
  ? { color: palette.ink, backgroundColor: palette.term, ...(font ? { fontFamily: font.family, fontSize: font.size } : {}), lineHeight: CH }
  : {};
/** What the ADE mounts for a view: the view itself in a terminal, the view in the window's text style in a window. */
export const rooted = (C: any) => (inWindow ? () => <View style={{ flexGrow: 1, ...windowText }}>{<C />}</View> : C);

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
  return <Text numberOfLines={p.numberOfLines} style={{ color: tone("d"), ...(p.style ?? {}) }}>{p.children}</Text>;
}
export function Dim(p: Kids & { style?: any; numberOfLines?: number }) {
  return <Text numberOfLines={p.numberOfLines} style={{ color: tone("dd"), ...(p.style ?? {}) }}>{p.children}</Text>;
}

export type ButtonKind = "primary" | "secondary" | "danger" | "ghost";
/** A button as the board draws it; `[Label]` without colour. Its label is `text`, or its text child. */
export function Button(p: Kids & { text?: string; kind?: ButtonKind; disabled?: boolean; onPress?: () => void }) {
  const k = () => p.kind ?? "secondary";
  const bg = () => (p.disabled ? tone("chip") : k() === "primary" ? tone("pri") : k() === "danger" ? tone("er") : k() === "ghost" ? undefined : tone("chip"));
  const fg = () => (p.disabled ? tone("dd") : k() === "primary" ? tone("onPri") : k() === "danger" ? tone("term") : k() === "ghost" ? tone("ac") : tone("ink"));
  return (
    <Text
      onPress={() => (p.disabled ? undefined : p.onPress?.())}
      style={{ backgroundColor: bg(), color: fg(), fontWeight: k() === "primary" || k() === "danger" ? "700" : "400" }}
    >
      {colourOn() ? ` ${textOf(p)} ` : `[${textOf(p)}]`}
    </Text>
  );
}

/** A one-glyph button (`⋯`, `↻`); `Close` is its ✕. */
export function IconButton(p: { icon: string; tone?: Token; onPress?: () => void }) {
  return (
    <Text onPress={p.onPress} style={{ color: tone(p.tone ?? "d") }}>
      {`${p.icon} `}
    </Text>
  );
}
export function Close(p: { onPress?: () => void; dim?: boolean }) {
  return <IconButton icon="✕" tone={p.dim ? "dd" : "d"} onPress={p.onPress} />;
}

/** A key chip (`.kbd`): `k`, or its text child. */
export function Kbd(p: Kids & { k?: string }) {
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
  return <Text style={{ backgroundColor: bg(), color: fg() }}>{` ${p.text} `}</Text>;
}

/** A chip (`.chip`): a filter or a count; `on` in the accent, bold. */
export function Chip(p: { text: string; on?: boolean; onPress?: () => void }) {
  return (
    <Text onPress={p.onPress} style={{ backgroundColor: tone("chip"), color: p.on ? tone("ac") : tone("d2"), fontWeight: p.on ? "700" : "400" }}>
      {colourOn() || !p.on ? ` ${p.text} ` : `[${p.text}]`}
    </Text>
  );
}

/** A row of tabs. */
export function Tabs(p: Kids) {
  return <View style={row}>{p.children}</View>;
}
/** A tab: the shown one bold on the selection's tint; `glyph` before its title, ✕ after when `onClose`. */
export function Tab(p: { title: string; on?: boolean; glyph?: string; glyphTone?: Token; onPress?: () => void; onClose?: () => void }) {
  const bg = () => (p.on ? tone("sel") : undefined);
  return (
    <Text numberOfLines={1}>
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
  return (
    <Text numberOfLines={1}>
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
  return (
    // The press is the text's, never the filled box's: nsh draws a pressable box with a fill as a control, its
    // text in the fill's hue and bold.
    <View hoverStyle={{ backgroundColor: sel() }} style={{ ...row, backgroundColor: p.selected ? sel() : undefined }}>
      {/* One paragraph of spans: a glyph in a Text of its own is laid out as a status dot, a cell apart. */}
      <Text onPress={p.onPress} numberOfLines={1} style={{ flexGrow: p.note ? 0 : 1, flexShrink: 1 }}>
        {p.glyph ? (
          <Text style={{ color: p.glyphColor ? (colourOn() ? p.glyphColor : undefined) : tone(loud() ? "ac" : (p.glyphTone ?? "d")) }}>{`${pad()}${p.glyph} `}</Text>
        ) : null}
        <Text style={{ fontWeight: p.bold || loud() ? "700" : "400", color: p.dim ? tone("dd") : undefined }}>{`${p.glyph ? "" : pad()}${textOf(p)}`}</Text>
      </Text>
      {/* The note: a text of its own beside the row's, one line, taking what is left: nsh cuts it there. */}
      {p.note ? (
        <Text onPress={p.onPress} numberOfLines={1} style={{ flexGrow: 1, flexShrink: 1000, color: tone("dd") }}>{`  ${p.note}`}</Text>
      ) : null}
      {spans() ? (
        <Text onPress={p.onPress} numberOfLines={1}>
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
  return (
    <View style={{ flexDirection: "column" }}>
      <View style={{ ...row, backgroundColor: tone("bar") }}>
        <Text numberOfLines={1} style={{ flexGrow: 1, fontWeight: "700" }}>{` ${p.title}`}</Text>
        {p.right ?? null}
      </View>
      {p.children ?? null}
    </View>
  );
}

/** A git status letter, or ● for a folder holding a change. */
export type Mark = "M" | "A" | "D" | "R" | "?" | "U" | "●" | "";
export const MARK_TONE: Record<Exclude<Mark, "">, Token> = { M: "at", A: "ok", "?": "ok", D: "er", U: "er", R: "ch", "●": "at" };
/** ` M` in its colour (a space first: a lone glyph would sit a cell apart); nothing for no mark. */
export function StatusMark(p: { mark: Mark }) {
  return <Text style={{ color: p.mark ? tone(MARK_TONE[p.mark]) : undefined }}>{p.mark ? ` ${p.mark}` : ""}</Text>;
}

export type NoticeKind = "ok" | "at" | "er" | "info";
const NOTICE: Record<NoticeKind, [string, Tint]> = { ok: ["✓", "ok"], at: ["◆", "at"], er: ["✗", "er"], info: ["●", "lv"] };
/** A tinted line: ✓ done, ◆ needs you, ✗ failed, ● info; the glyph reads without colour. */
export function Notice(p: Kids & { kind: NoticeKind; text?: string; panel?: boolean }) {
  const n = () => NOTICE[p.kind] ?? NOTICE.info;
  const t = () => TINT[n()[1]];
  return (
    <View style={{ ...row, backgroundColor: tone(p.panel ? t()[2] : t()[1]) }}>
      <Text numberOfLines={1} style={{ flexGrow: 1, color: tone(t()[0]) }}>{` ${n()[0]} ${textOf(p)}`}</Text>
    </View>
  );
}

/** nsh's Input, with a muted `label` line above it and a muted placeholder. Every Input prop passes through. */
export function Field(p: { label?: string; [k: string]: any }) {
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
  return (
    <Text numberOfLines={1} style={{ color: tone(p.tone ?? "dd") }}>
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
  const TreeRow = (r: { e: TreeEntry }) => (
    <View style={{ flexDirection: "row" }}>
      <Text>{"  ".repeat(r.e.depth) + (r.e.folder ? ((p.expanded ?? []).includes(r.e.id) ? "▾ " : "▸ ") : "  ")}</Text>
      <Text style={{ flexGrow: 1, color: r.e.disabled ? tone("dd") : undefined }}>{r.e.label}</Text>
      <StatusMark mark={p.mark?.(r.e) ?? ""} />
    </View>
  );
  return <NshTree {...p} renderItem={(e: TreeEntry) => <TreeRow e={e} />} />;
}
