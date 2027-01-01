// `@getorrery/app/ui`: Orrery's components, themed to the desktop app's graphite palette (harness decision 0158), and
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

import type { Found, Mark as ThreadInfo, Place, PressAt } from "./index";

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
/** A key or a chord as every key hint shows it (`Ctrl+Shift+P`; `⌃⇧P` on macOS's desktop). */
export declare function keyText(chord: string): string;
/** `text` cut in its middle to at most `max` characters (`C:\Users\…\src\main.rs`); show the whole as a tooltip when cut. Counts characters, not points. */
export declare function cutMiddle(text: string, max: number): string;
/** `14:32` today, else `2026-12-27 14:32`, in the person's own time; both in milliseconds since 1970. */
export declare function clockText(at: number, now: number): string;
/** A `tooltip` prop's value in the kit's look (`.o-tip`), or `undefined` for no text: `tooltip={tip(full)}`. */
export declare function tip(text?: string | null): El | undefined;
/** The keyboard focus ring (`--ui-ring`): a hand-built pressable takes `focusVisibleStyle={focusRing()}`. */
export declare function focusRing(): { boxShadow: string };
/** The board's type scale (`--fs-*`): every desktop font size is one of these. */
export declare const fs: { readonly micro: 10.5; readonly tag: 11; readonly badge: 12; readonly meta: 13; readonly body: 14; readonly sm: 16; readonly md: 18; readonly lg: 20; readonly xl: 28 };
/** The board's radii (`--r-*`): xs a key chip's, pill any round end. */
export declare const radius: { readonly xs: 4; readonly sm: 5; readonly md: 8; readonly lg: 12; readonly xl: 15; readonly pill: 999 };
/** A view's toolbar height, in points: `ViewBar` draws it. */
export declare const TOOLBAR_H: number;
/** A view's toolbar: the row under its tabs, `TOOLBAR_H` high, a rule under it; children left to right. A terminal draws one row. */
export declare function ViewBar(p: { children?: unknown; style?: object }): El;
/** A top-bar tab's props on the desktop (its ground, its hover): spread into its `View`. */
export declare function deskTab(on: boolean): { style: { backgroundColor: string }; hoverStyle?: { backgroundColor: string } };
/** The selected top-bar tab's 2-point accent line: put it inside the tab's `View`. */
export declare function deskTabLine(): El;
/** The desktop form's fonts and surfaces (design/ds/orrery: graphite, or paper in the light theme). Read them as you draw, never into a constant: the theme can change while Orrery runs. */
export declare const ds: {
  readonly ui: string; readonly mono: string; readonly brand: string; readonly bg: string; readonly panel: string; readonly well: string;
  readonly hair: string; readonly hair2: string; readonly hover: string; readonly elev: string;
  readonly elevHover: string; readonly ind: string; readonly ring: string; readonly onSolid: string;
  readonly tabHover: string; readonly priHover: string; readonly erHover: string; readonly onRing: string;
  readonly scrim: string; readonly scrimDim: string; readonly scrimPane: string;
  /** `boxShadow` values: raised surfaces, the palette's box, a switch's knob. */
  readonly shadow: string; readonly shadowLg: string; readonly knob: string;
  /** A checkbox's border, fill and mark (`--check-*`). */
  readonly checkLine: string; readonly checkFill: string; readonly checkOn: string;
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
/** An icon button's three sizes: sm 24, md 28 (default), lg 34 points. */
export type IconButtonSize = "sm" | "md" | "lg";
/** A one-icon button: `icon` is a name in `ICONS` or one glyph; `title` its tooltip on the desktop; `active` draws it pressed; `kind` fills it (primary: Start, danger: Stop); a numeric `size` snaps to the nearest of the three; `busy`: its work runs: a still ring in place of the icon, and a press does nothing (a second Refresh while one reads). */
export declare function IconButton(p: { icon: string; tone?: Token; title?: string; label?: string; active?: boolean; size?: IconButtonSize | number; kind?: "primary" | "danger"; onPress?: (e?: any) => void; busy?: boolean }): El;
/** A ring with one side open: work running. Still: no timer runs for it. */
export declare function Ring(p: { size?: number; color?: string }): El;
/** A count as a badge reads it: over 99 is "99+". */
export declare function countText(n: number): string;
export declare function Close(p: { onPress?: Press; dim?: boolean }): El;
export declare function Kbd(p: { k?: string; children?: unknown }): El;
export declare function Badge(p: { text: string; tint?: Tint; panel?: boolean; fg?: string; bg?: string }): El;
export declare function Chip(p: { text: string; on?: boolean; onPress?: Press }): El;
export declare function Tabs(p: { children?: unknown }): El;
/** `count`: the muted badge after the title; 0 or none shows nothing, over 99 reads 99+. */
export declare function Tab(p: { title: string; on?: boolean; glyph?: string; glyphTone?: Token; count?: number; onPress?: Press; onClose?: Press }): El;
export declare function Toggle(p: { options: string[]; value: string; onChange?: (value: string) => void }): El;
/** One choice of a `Seg`: its icon, and the word a tooltip and a screen reader say. No icon: the word is drawn. */
export interface SegOption {
  value: string;
  icon?: IconName;
  label: string;
}
/** A segmented switch of icons, 24 × 24 each, the chosen one raised; `text` draws each label after its icon, and an option with no icon is its label. Left and right move the choice. A terminal draws a `Toggle`. */
export declare function Seg(p: { options: SegOption[]; value: string; onChange?: (value: string) => void; label?: string; text?: boolean }): El;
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
  /** The desktop's compact row (24 points high, its icon buttons still 24). */
  dense?: boolean;
  onPress?: Press;
}): El;
export declare function Section(p: { title: string; right?: unknown; children?: unknown }): El;
export declare function StatusMark(p: { mark: Mark }): El;
export declare function Notice(p: { kind: NoticeKind; text?: string; children?: unknown; panel?: boolean }): El;
/** nsh's Input with a muted label above; every Input prop passes through. */
export declare function Field(p: { label?: string; [k: string]: any }): El;
export declare function Divider(p: { width?: number; tone?: Token }): El;
export declare const Rule: typeof Divider;
/** A file's git state, as a tree row draws it. */
export type GitState = "modified" | "added" | "untracked" | "deleted" | "renamed" | "conflicted" | "ignored";
/** Each state's colour token (the board's `--vcs-*`). */
export declare const VCS: Record<GitState, Token>;
/** Each state's letter at a file row's end. */
export declare const VCS_LETTER: Record<GitState, string>;
/** The state a folder takes from what it holds: the strongest (conflicted, modified, renamed, added, deleted, untracked, ignored). */
export declare function strongest(states: (GitState | undefined)[]): GitState | undefined;
/** What a tree row shows of git: its state, lines added and removed, and (a folder) how many changed under it. */
export interface GitInfo {
  state?: GitState;
  add?: number;
  del?: number;
  count?: number;
}
/** A checkbox's three states: `some` is part of a group checked. */
export type CheckState = "on" | "off" | "some";
/** A tree's row: the name in its git state's colour, `+a −d`, a file's letter or a folder's count; `check` puts an indented checkbox first. */
export declare function TreeRow(p: { label: string; depth: number; folder?: boolean; open?: boolean; git?: GitInfo; plainName?: boolean; hint?: string; selected?: boolean; disabled?: boolean; check?: CheckState; checkName?: string; onCheck?: Press; onPress?: Press }): El;
/** nsh's Tree with Orrery's row: `git(entry)` (or `mark(entry)`) colours it; `check(entry)` adds a checkbox; a `renderItem` replaces the row. */
export declare function Tree(p: { items: unknown[]; expanded?: string[]; mark?: (e: TreeEntry) => Mark; git?: (e: TreeEntry) => GitInfo | undefined; check?: (e: TreeEntry) => CheckState | undefined; onCheck?: (e: TreeEntry) => void; renderItem?: (e: TreeEntry) => unknown; [k: string]: any }): El;
/** The icons a view may name; the terminal draws each as one character. */
export declare const ICONS: Record<string, string>;
export type IconName = string;
/** An icon by name (`ICONS`), or any one character. */
export declare function Icon(p: { name: IconName; size?: number; tone?: Token; color?: string }): El;
/** A file's icon by its name (`a.test.ts`, `Cargo.toml`), in its own colours; the plain file for an unknown one. The desktop only. */
export declare function FileIcon(p: { name: string; size?: number }): El;
/** A modal over the screen (nsh keeps `Dialog` for its own): a title, its content, a row of buttons (`footer`); `esc` and a press outside call `onClose`. */
export type ModalSize = "sm" | "md" | "lg";
/** Each modal size's width in points: sm 480, md 600 (default), lg 880. */
export declare const MODAL_W: Record<ModalSize, number>;
export declare function Modal(p: { title: string; size?: ModalSize; width?: number; height?: number; bare?: boolean; onClose?: () => void; footer?: unknown; children?: unknown }): El;

/** Children in a column, `gap` points apart (12 by default). */
export declare function Stack(p: { children?: unknown; gap?: number; style?: object }): El;
/** Children in a row, centred on its line, `gap` points apart (8 by default). */
export declare function Columns(p: { children?: unknown; gap?: number; align?: "center" | "flex-start" | "flex-end" | "stretch"; style?: object }): El;
/** Empty room: `size` points (whole cells in a terminal), or all that is left. */
export declare function Spacer(p: { size?: number }): El;
/** A menu's box (180 to 320 points wide on the desktop): it only draws; place it with `style`. `openMenu` draws one with the keys and the placing done. */
export declare function MenuList(p: { children?: unknown; width?: number; style?: object }): El;
/** One choice of a menu: an icon then the text, `keys` dim at the right, a tick when `checked`. */
export declare function MenuRow(p: { text: string; icon?: IconName; keys?: string; checked?: boolean; danger?: boolean; disabled?: boolean; onPress?: Press }): El;
export declare function MenuRule(): El;
/** A group's title in a menu: small capitals, dim. */
export declare function MenuLabel(p: { text: string }): El;
/** An item of `openMenu`'s menu: a submenu when it has `sub`. Every item leads with an icon. */
export interface MenuItemEntry {
  id: string;
  label: string;
  icon?: IconName;
  /** Its shortcut, as the keys are written (`F2`, `ctrl+w`). */
  keys?: string;
  danger?: boolean;
  disabled?: boolean;
  checked?: boolean;
  sub?: MenuEntry[];
}
/** An item, a rule (`"sep"`), or a group's title. */
export type MenuEntry = MenuItemEntry | "sep" | { section: string };
/** Where a menu opens: under this box, in the window's points (a pointer is a box of 1). */
export type MenuAt = { x: number; y: number; w?: number; h?: number };
/**
 * Desktop: opens a menu under `at` (one at a time), drawn by the app in the board's look, with the keys (arrows,
 * Home, End, Enter, Space, Right into a submenu, Left out, Esc, a letter) and the placing (it flips at the window's
 * edges) done; `pick` gets the id chosen, after it has gone; `onClose` hears it go. Needs `MenuHost` in the window.
 */
export declare function openMenu(entries: MenuEntry[], pick: (id: string) => void, at: MenuAt, onClose?: (picked: string | null) => void): void;
/** Closes the open menu, nothing chosen. */
export declare function closeMenu(): void;
/** A menu is open. */
export declare function menuOpen(): boolean;
/** A key for the open menu (`up`, `down`, `home`, `end`, `enter`, `space`, `left`, `right`, `escape`, a character), from a control that kept the focus; false when none is open. */
export declare function menuKey(key: string): boolean;
/** Where `openMenu` draws its menus: mount it once in the window. */
export declare function MenuHost(): El;
/** A hint shown while the pointer rests on `children`, on the desktop; a terminal shows the children only. */
export declare function Tip(p: { children?: unknown; text: string }): El;
export type PickOption = string | { value: string; label?: string; icon?: IconName };
/**
 * A dropdown (nsh keeps `Select`): a press, Enter, Space or Down lists the options under it as a menu, the chosen one
 * checked, a filter field over them past ten. A terminal draws ` value ▾ ` and a press moves to the next option.
 * `label` is what a screen reader says for it.
 */
export declare function Pick(p: { options: PickOption[]; value: string; onChange?: (value: string) => void; placeholder?: string; width?: number; disabled?: boolean; onOpenChange?: (open: boolean) => void; label?: string }): El;
/** An on/off switch (nsh keeps `Switch`), its label after it. A terminal draws `[on]` / `[off]`. */
export declare function OnOff(p: { on: boolean; label?: string; onChange?: (on: boolean) => void; disabled?: boolean }): El;
/**
 * Writes one of the view's own settings, `[extensions.<its id>] <key> = <value>` in Orrery's config.toml, as writing
 * it by hand does: only a key its `orrery.toml` declares under `[settings]`, with one of the values listed there. A
 * refusal says why and the fix.
 */
export declare function saveSetting(key: string, value: string): Promise<{ ok: true } | { ok: false; why: string }>;
/** A checkbox (nsh keeps `Checkbox`), its label after it: `state` on, off or `some` (`checked`/`mixed` say the same); `name` is what a screen reader says with no label drawn. */
export declare function Check(p: { checked?: boolean; mixed?: boolean; state?: CheckState; label?: string; name?: string; onChange?: (checked: boolean) => void; disabled?: boolean }): El;
/** A column of a `TableView`: `width` in cells; without one it shares what is left. */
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
/**
 * A table (nsh keeps `Table`): a header, then a row per item; `sortable`: pressing a header sorts by it.
 *
 * `scroll` in place of `rows` is for thousands of rows, on the desktop only (a terminal draws no row of it): it fills
 * its box, keeps its titles in view, scrolls both ways and asks for the rows in view and 50 around them. Its cells are
 * text, on one line (a line end reads `⏎`, 1,000 letters at most); a column with no `width` is 120 points. The arrows,
 * Page Up and Down, Home and End (with ctrl: the first and last row) move the picked cell and ctrl+c copies all of it,
 * a line end or a tab as a space, so one a view; `sortable` and `onPress` do nothing there.
 */
export declare function TableView(p: { columns: TableColumn[]; rows?: Record<string, any>[]; scroll?: TableScroll; sortable?: boolean; onPress?: (row: Record<string, any>, index: number) => void; empty?: string }): El;
/** `rows` ordered by `sort` (numbers as numbers, the rest as text); a copy. */
export declare function sortRows<R extends Record<string, any>>(rows: R[], sort: { key: string; desc?: boolean } | null | undefined): R[];
/** An empty state: an icon, one line, an optional dim `body`, at most one `action` (a Button); `tone="error"` draws a failure (red well, `x-circle`). */
export declare function Empty(p: { text: string; icon?: IconName; body?: string; action?: unknown; tone?: "error" }): El;
/**
 * A Markdown document (GitHub's). On the desktop in the old ADE's reading look (code cards with their language,
 * bordered tables); raw HTML shows as text, front matter as a yaml card. Links open outside the app.
 */
export declare function Markdown(p: {
  markdown: string;
  selectable?: boolean;
  onLinkPress?: (e: { url?: string }) => void;
  /** What an image's `src` shows as (a `data:` URL from `readImage`, an https URL), or nothing: then its alt text, muted. */
  loadImage?: (src: string) => Promise<string | undefined>;
  /** `"report"`: a link only calls `onLinkPress`, which opens it (`openUrl`); `"open"` (default) opens it too. */
  links?: "open" | "report";
  /** `false`: tables and code blocks draw no sideways bar of their own, for a caller that scrolls them itself. */
  scrollbars?: boolean;
  /** The selection changed: its text (empty when none), where it starts in the whole text, its box in the view and in the window. */
  onSelectionChange?: (e: { text?: string; start?: number; bounds?: unknown; pageBounds?: unknown }) => void;
}): El;
/** Loading: `rows` bars as tall as the rows that replace them (2 by default); `text` says what is being fetched. */
export declare function Loading(p: { text?: string; rows?: number }): El;
/** A search box: nsh's Input after a search icon; every Input prop passes through. */
export declare function SearchField(p: { placeholder?: string; [k: string]: any }): El;
/** A drag handle between two panes: `onDrag(dx, dy)` hears the distance from where the press went down. */
export declare function Splitter(p: { vertical?: boolean; onDrag?: (dx: number, dy: number) => void; onEnd?: (dx: number, dy: number) => void }): El;
/** The colour of a comment's writer (`MarkBy.tone`), or `undefined` without colour. */
export declare function whoTone(tone: number): string | undefined;
/**
 * A thread's circle (decision 0217): its number of comments in the colour of who began it, `✓` once resolved. `of` is a
 * `Mark` of `threads.of()`; the press's event is what `threads.open(of.thread, event)` takes. `size` is its width
 * (24); `on` rings it, its card open. An app before decision 0217 has none: read it from `import * as kit`.
 */
export declare function ThreadMark(p: {
  of: ThreadInfo;
  size?: number;
  on?: boolean;
  /** Stands in it in place of the count, and is said in its label: the number of a spot on a picture. An older app draws the count. */
  text?: string;
  onPress?: (e?: PressAt) => void;
}): El;
/** Where a thread stands, in words: `src/cart.ts · line 40`, `shots/login.png · number 2`; `at` is where `threads.find` found it now. */
export declare function threadPlace(place: Place, at?: Found | null): string;
/**
 * A thread's words between the lines of a diff (a `DiffView` annotation), folding to its circle; or, with `onClose`,
 * a card of 360 points to float beside a line. `at` is what `threads.find` answered (moved, changed, null: not found
 * now). It never takes words: **Reply** and **Resolve…** call `onOpen`, for `threads.open(of.thread, at)`. Without
 * `words` (the extension may not read the workspace) it says how many there are. Desktop only.
 */
export declare function ThreadNote(p: { of: ThreadInfo; at?: Found | null; onOpen: (at: { x: number; y: number }) => void; onClose?: Press }): El;
/**
 * Over a file or its diff: "2 comments cannot be found here now", how many of its open threads (`of`) stand on no line
 * of it, their ids not in `found`; for a picture, those on an earlier one of that file. Nothing when each has its line. A press is `threads.open(undefined, at)`.
 */
export declare function ThreadsLost(p: { of: ThreadInfo[]; found: string[]; onPress: (e?: PressAt) => void }): El;
/**
 * A pane that holds a `List` and shows only while `on`: hidden, never taken out. A `List` taken out of the tree and put
 * back can show blank rows. Make it once, outside any expression. An older app has none: ask for `kit.Kept`, from `import * as kit`.
 */
export declare function Kept(p: { on: boolean; style?: any; children?: any }): El;
/**
 * nsh's `DiffView` (the same props, events and `ref`) for texts that change while they are read: a new `oldValue`,
 * `newValue` or `patch` keeps the change at the top of the view at its height, where `DiffView` keeps the distance from
 * the top. It fills its box, however few its lines. Make one per file. An older app has none: `kit.DiffStay ?? DiffView`, from `import * as kit`.
 */
export declare function DiffStay(p: { [k: string]: any }): El;
/**
 * A launcher's chip: its glyph in its colour on a square of that colour; `size` in points (18). `brand` (the launcher's
 * id) draws its real mark on the desktop (`BRAND_PATHS`; `orrery`: the `Logo`); `dim` its dimmed ink; `label` its name.
 */
export declare function AgentIcon(p: { glyph: string; color?: string; size?: number; brand?: string; dim?: boolean; label?: string }): El;
/** The launcher ids that have a real mark (24-unit SVG paths, filled even-odd). */
export declare const BRAND_PATHS: Record<string, string>;
/** Orrery's mark, the Monogram, as the design draws it, `size` points square (24). A terminal draws `◉`. */
export declare function Logo(p: { size?: number; wordmark?: number }): El;
