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
/** The board's colours (theme graphite). */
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
/** `[Label]` without colour. The label is `text`, or the text child. */
export declare function Button(p: { text?: string; children?: unknown; kind?: ButtonKind; disabled?: boolean; onPress?: Press }): El;
export declare function IconButton(p: { icon: string; tone?: Token; onPress?: Press }): El;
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
