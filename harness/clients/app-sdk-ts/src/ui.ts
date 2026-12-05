// `@getorrery/app/ui`: Orrery's components, themed to the ADE's graphite palette (harness decision 0158), and
// the nsh components a view draws with, re-exported from the one nsh the app pins (=0.6.1, decision 0141 §3).
// A view imports from here, never from `nsh` directly, so a bump of nsh changes this list in one place.
// nsh names from https://nsh.dev/modules and https://nsh.dev/elements (0.6.1). `If` and `Each` are globals in
// nsh's TSX: no import.
//
// Orrery's components are declarations only: inside the app this module is the app's own
// (harness/clients/app/ui/sdk/ui.tsx); keep the two in step. Where both name a thing (`Button`, `Tabs`, `Tab`,
// `Toggle`, `Tree`) Orrery's wins.

/** The nsh version these names are pinned to. */
export const NSH_VERSION = "0.6.1";

export {
  // Primitives.
  ErrorBoundary,
  View,
  Text,
  Scroll,
  List,
  Image,
  Canvas,
  Overlay,
  // Reactivity.
  signal,
  computed,
  effect,
  batch,
  untracked,
  cleanup,
  // Keys: `keymap.bind("s", handler, { when: "notEditing" })`.
  keymap,
} from "nsh";
export type { Component } from "nsh";

export {
  Accordion,
  AlertDialog,
  Avatar,
  AvatarGroup,
  Checkbox,
  Collapsible,
  ContextMenu,
  DataTable,
  Dialog,
  DiffView,
  Editor,
  HoverCard,
  Input,
  Link,
  Menu,
  MenuItem,
  MenuSeparator,
  NumberInput,
  Pagination,
  Popover,
  Progress,
  Radio,
  RadioGroup,
  ResizablePanel,
  ResizablePanelGroup,
  Scrollbar,
  Select,
  Sheet,
  Slider,
  SplitView,
  Submenu,
  Switch,
  Table,
  TextView,
  Toast,
  ToggleGroup,
  Toolbar,
  ToolbarGroup,
  ToolbarSeparator,
  Tooltip,
} from "nsh/base";

type El = unknown;
type Press = () => void;

/** One cell is 8 × 16 points. */
export declare const CW: number;
export declare const CH: number;
/**
 * True in the desktop client (harness decision 0163): every component draws its desktop form, in points and
 * proportional type. Set by the host; a view reads it to draw something of its own for the desktop.
 */
export declare const desktop: boolean;
/** A text kept to `n` lines on the desktop: spread it into the Text's `style` (nsh reads `numberOfLines` from the style, never as a prop). */
export declare function clamp(n?: number): { numberOfLines?: number };
/** The desktop form's fonts and surfaces (design/ds/orrery: graphite, or paper in the light theme). Read them as you draw, never into a constant: the theme can change while Orrery runs. */
export declare const ds: {
  readonly ui: string; readonly mono: string; readonly bg: string; readonly panel: string; readonly well: string;
  readonly hair: string; readonly hair2: string; readonly hover: string; readonly elev: string;
  readonly elevHover: string; readonly ind: string; readonly ring: string; readonly onSolid: string;
  readonly tabHover: string; readonly priHover: string; readonly erHover: string; readonly onRing: string;
  readonly scrim: string; readonly scrimDim: string; readonly scrimPane: string;
  /** `boxShadow` values: raised surfaces, the palette's box, a switch's knob. */
  readonly shadow: string; readonly shadowLg: string; readonly knob: string;
};
/** The desktop's theme: `dark` (the default), `light`, or `system` (the OS's, followed). */
export type Look = "dark" | "light" | "system";
/** Rises each time the desktop's tokens change. */
export declare const look: { (): number };
/** Shows the desktop in `theme`; nsh's own components follow. No-op in a terminal. */
export declare function setLook(theme?: string): void;
/** The board's colours (graphite; paper in the desktop's light theme). */
export declare const palette: {
  readonly term: string; readonly bar: string; readonly chip: string; readonly ink: string; readonly d2: string;
  readonly d: string; readonly dd: string; readonly ac: string; readonly pri: string; readonly onPri: string;
  readonly lv: string; readonly ok: string; readonly at: string; readonly er: string; readonly ch: string;
  readonly sel: string; readonly selP: string; readonly bgOk: string; readonly bgAt: string; readonly bgEr: string;
  readonly bgLv: string; readonly bgAc: string; readonly bgOkP: string; readonly bgAtP: string; readonly bgErP: string;
};
export type Token = keyof typeof palette;
/** Colour is on (no NO_COLOR); reactive. */
export declare function colour(): boolean;
/** A token's colour, or `undefined` without colour. */
export declare function tone(t: Token | undefined): string | undefined;

export type ButtonKind = "primary" | "secondary" | "danger" | "ghost";
export type ButtonSize = "sm" | "md" | "lg";
export type Tint = "ok" | "at" | "er" | "lv" | "ac" | "d";
export type Mark = "M" | "A" | "D" | "R" | "?" | "U" | "●" | "";
export type NoticeKind = "ok" | "at" | "er" | "info";
export declare const MARK_TONE: Record<Exclude<Mark, "">, Token>;
/** What a Tree's `renderItem` is given: the item, never its state. */
export interface TreeEntry {
  id: string;
  label: string;
  depth: number;
  folder: boolean;
  disabled: boolean;
}

export declare function Muted(p: { children?: unknown; style?: object; numberOfLines?: number }): El;
export declare function Dim(p: { children?: unknown; style?: object; numberOfLines?: number }): El;
/** `[Label]` without colour. The label is `text`, or the text child; `icon` (a name in `ICONS`) leads it; `size` is the desktop's height (sm 22, md 28, lg 34 points). */
export declare function Button(p: { text?: string; children?: unknown; kind?: ButtonKind; icon?: IconName; size?: ButtonSize; disabled?: boolean; onPress?: Press }): El;
/** A one-icon button: `icon` is a name in `ICONS` or one glyph; `title` its tooltip on the desktop; `active` draws it pressed. */
export declare function IconButton(p: { icon: string; tone?: Token; title?: string; active?: boolean; size?: number; onPress?: Press }): El;
export declare function Close(p: { onPress?: Press; dim?: boolean }): El;
export declare function Kbd(p: { k?: string; children?: unknown }): El;
export declare function Badge(p: { text: string; tint?: Tint; panel?: boolean; fg?: string; bg?: string }): El;
export declare function Chip(p: { text: string; on?: boolean; onPress?: Press }): El;
export declare function Tabs(p: { children?: unknown }): El;
export declare function Tab(p: { title: string; on?: boolean; glyph?: string; glyphTone?: Token; onPress?: Press; onClose?: Press }): El;
export declare function Toggle(p: { options: string[]; value: string; onChange?: (value: string) => void }): El;
/** Text at a row's end with its colour: `["+8", "ok"]`. */
export type Span = [text: string, tone?: Token];
export declare function Row(p: {
  text?: string;
  /** Dim text after the row's own, in the same line: cut first in a narrow panel. */
  note?: string;
  children?: unknown;
  glyph?: string;
  glyphTone?: Token;
  /** A colour of the glyph's own (`#rrggbb`, a brand's): kept when selected, gone without colour. */
  glyphColor?: string;
  /** Cells before the glyph: a tree's depth. */
  indent?: number;
  /** The text bold: a folder's name. */
  bold?: boolean;
  /** Selected shows the tint only: the glyph keeps its colour, the text its weight. */
  quiet?: boolean;
  /** An element, or spans drawn flush right a cell before the edge: `[["+8", "ok"], [" -3", "er"]]`. */
  trailing?: unknown | Span[];
  selected?: boolean;
  dim?: boolean;
  panel?: boolean;
  onPress?: Press;
}): El;
export declare function Section(p: { title: string; right?: unknown; children?: unknown }): El;
export declare function StatusMark(p: { mark: Mark }): El;
export declare function Notice(p: { kind: NoticeKind; text?: string; children?: unknown; panel?: boolean }): El;
/** nsh's Input with a muted label above; every Input prop passes through. */
export declare function Field(p: { label?: string; [k: string]: any }): El;
export declare function Divider(p: { width?: number; tone?: Token }): El;
export declare const Rule: typeof Divider;
/** nsh's Tree with one ▸/▾ and `mark(entry)` as a StatusMark; a `renderItem` replaces the row. */
export declare function Tree(p: { items: unknown[]; expanded?: string[]; mark?: (e: TreeEntry) => Mark; renderItem?: (e: TreeEntry) => unknown; [k: string]: any }): El;
/** The icons a view may name; the terminal draws each as one character. */
export declare const ICONS: Record<string, string>;
export type IconName = string;
/** An icon by name (`ICONS`), or any one character. */
export declare function Icon(p: { name: IconName; size?: number; tone?: Token; color?: string }): El;
/** A modal over the screen (nsh keeps `Dialog` for its own): a title, its content, a row of buttons (`footer`); `esc` and a press outside call `onClose`. */
export declare function Modal(p: { title: string; width?: number; onClose?: () => void; footer?: unknown; children?: unknown }): El;

/** Children in a column, `gap` points apart (12 by default). */
export declare function Stack(p: { children?: unknown; gap?: number; style?: object }): El;
/** Children in a row, centred on its line, `gap` points apart (8 by default). */
export declare function Columns(p: { children?: unknown; gap?: number; align?: "center" | "flex-start" | "flex-end" | "stretch"; style?: object }): El;
/** Empty room: `size` points (whole cells in a terminal), or all that is left. */
export declare function Spacer(p: { size?: number }): El;
/** A menu's box: it only draws. Put it in nsh's `Popover` or `ContextMenu`, or place it with `style`. */
export declare function MenuList(p: { children?: unknown; width?: number; style?: object }): El;
/** One choice of a menu: an icon then the text, `keys` dim at the right, a tick when `checked`. */
export declare function MenuRow(p: { text: string; icon?: IconName; keys?: string; checked?: boolean; danger?: boolean; disabled?: boolean; onPress?: Press }): El;
export declare function MenuRule(): El;
/** A hint shown while the pointer rests on `children`, on the desktop; a terminal shows the children only. */
export declare function Tip(p: { children?: unknown; text: string }): El;
export type PickOption = string | { value: string; label?: string; icon?: IconName };
/** A dropdown (nsh keeps `Select`). A terminal draws ` value ▾ ` and a press moves to the next option. */
export declare function Pick(p: { options: PickOption[]; value: string; onChange?: (value: string) => void; placeholder?: string; width?: number; disabled?: boolean; onOpenChange?: (open: boolean) => void }): El;
/** An on/off switch (nsh keeps `Switch`), its label after it. A terminal draws `[on]` / `[off]`. */
export declare function OnOff(p: { on: boolean; label?: string; onChange?: (on: boolean) => void; disabled?: boolean }): El;
/** A checkbox (nsh keeps `Checkbox`), its label after it; `mixed` is some of a group. */
export declare function Check(p: { checked: boolean; mixed?: boolean; label?: string; onChange?: (checked: boolean) => void; disabled?: boolean }): El;
/** A column of a `TableView`: `width` in cells; without one it shares what is left. */
export interface TableColumn {
  key: string;
  title: string;
  width?: number;
  align?: "left" | "right";
  mono?: boolean;
}
/** A table (nsh keeps `Table`): a header, then a row per item; `sortable`: pressing a header sorts by it. */
export declare function TableView(p: { columns: TableColumn[]; rows: Record<string, any>[]; sortable?: boolean; onPress?: (row: Record<string, any>, index: number) => void; empty?: string }): El;
/** `rows` ordered by `sort` (numbers as numbers, the rest as text); a copy. */
export declare function sortRows<R extends Record<string, any>>(rows: R[], sort: { key: string; desc?: boolean } | null | undefined): R[];
/** An empty state: an icon, one line, an optional dim `body`, at most one `action` (a Button). */
export declare function Empty(p: { text: string; icon?: IconName; body?: string; action?: unknown }): El;
/** Loading: `rows` bars as tall as the rows that replace them (2 by default); `text` says what is being fetched. */
export declare function Loading(p: { text?: string; rows?: number }): El;
/** A search box: nsh's Input after a search icon; every Input prop passes through. */
export declare function SearchField(p: { placeholder?: string; [k: string]: any }): El;
/** A drag handle between two panes: `onDrag(dx, dy)` hears the distance from where the press went down. */
export declare function Splitter(p: { vertical?: boolean; onDrag?: (dx: number, dy: number) => void; onEnd?: (dx: number, dy: number) => void }): El;
/** A launcher's chip: its glyph in its colour on a square of that colour; `size` in points (18). */
export declare function AgentIcon(p: { glyph: string; color?: string; size?: number }): El;
