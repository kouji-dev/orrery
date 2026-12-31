// Who draws a file of the Files pane (decision 0212): Files' own copy (Text), or a viewer, a pane kind whose manifest
// says which endings it `[opens]`. Pure, with no imports of the shell's state (node runs it, `viewers.test.ts`);
// `viewing.ts` holds what it is asked with and acts on it.
//
// Limits: one ending a name, its last (`plan.drawio.svg` is `svg`); a name with no dot (`Makefile`) has none.
import type { Item, Pane } from "./arrange.js";

/** `arrange.ts`' `FILES_PANE`, written again: node resolves no value import between two of these files. The test holds them equal. */
export const FILES = "files:editor";
/** The way that is always there: Files' own copy. */
export const TEXT = "text";

/** What is read of a pane kind (`tabs.ts`' `PaneKind`). */
export interface Kind {
  kind: string;
  ext: string;
  /** What its extension is called in the list. */
  extTitle?: string;
  title: string;
  icon?: string;
  opens?: string[];
  /** A folder's own extension brings it: never drawn without a press. */
  workspace?: true;
}
/** A press that counts for one file only. `folder`: on a folder's viewer, so an installed one of the same id does not inherit it, nor the reverse. */
export interface Once {
  way: string;
  folder?: boolean;
}
export interface Held {
  kinds: Kind[];
  /** The person's choice by ending: `text`, or a kind. */
  open: Record<string, string>;
  /** By `onceKey`. */
  once: Record<string, Once>;
  /** The copies that could not start (`copyKey`). */
  failed: string[];
}

export const onceKey = (pane: string, item: string) => `${pane}/${item}`;
/** The key of `kind`'s copy in `pane` (`arrange.ts`' `copyKey`, for the kind that draws). */
export const viewerKey = (kind: string, pane: string) => `${kind}@${pane}`;
export const pathOf = (i: Item) => (typeof i.props?.path === "string" ? i.props.path : i.id);

/** `C:/x/Sales.CSV` is `csv`, `.env` is `env`; null for a name with no dot. */
export function endingOf(path: string): string | null {
  const name = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1).toLowerCase();
  const at = name.lastIndexOf(".");
  return at < 0 || at === name.length - 1 ? null : name.slice(at + 1);
}

/** The viewers a file can be shown in, the person's by title, then its folder's. */
export function viewersOf(i: Item, kinds: Kind[]): Kind[] {
  const ending = endingOf(pathOf(i));
  if (ending === null) return [];
  return kinds
    .filter((k) => k.kind !== FILES && k.opens?.includes(ending))
    .sort((a, b) => Number(!!a.workspace) - Number(!!b.workspace) || a.title.localeCompare(b.title) || a.kind.localeCompare(b.kind));
}

/** The viewer that draws `i` in `p`; null: Files' own copy. */
export function drawnBy(p: Pane, i: Item | undefined, h: Held): string | null {
  if (p.kind !== FILES || !i) return null;
  const here = viewersOf(i, h.kinds);
  // What is not saved is never behind a view of the disk, and a caller that asked for changes or blame gets Files.
  if (!here.length || i.dirty || i.props?.form) return null;
  const runs = (k: Kind | undefined) => (k && !h.failed.includes(viewerKey(k.kind, p.id)) ? k.kind : null);
  const once = h.once[onceKey(p.id, i.id)];
  if (once?.way === TEXT) return null;
  const pressed = once && here.find((k) => k.kind === once.way && !!k.workspace === !!once.folder);
  if (pressed) return runs(pressed);
  const mine = here.filter((k) => !k.workspace);
  const choice = h.open[endingOf(pathOf(i))!];
  if (choice === TEXT) return null;
  const chosen = mine.find((k) => k.kind === choice);
  if (chosen) return runs(chosen);
  // Two and no choice: neither, so an install never takes an ending from another by its name.
  return mine.length === 1 ? runs(mine[0]) : null;
}

/** The viewers that draw any item of `p`, each once: one copy each. */
export const viewersIn = (p: Pane, h: Held): string[] => [...new Set((p.items ?? []).flatMap((i) => drawnBy(p, i, h) ?? []))];

/** The way after `now`, around: the viewers in their order, then Text. */
export function nextWay(ways: string[], now: string): string {
  return ways[(ways.indexOf(now) + 1) % ways.length];
}

/** What the switch calls `k`: about 120 points of 12-point text, or `whole`. A folder's says so first: its title is a repository's words, and may read "Text". */
export function wayLabel(k: Kind, whole = false): string {
  const most = whole ? Infinity : k.workspace ? 12 : 20;
  const title = k.title.length > most ? `${k.title.slice(0, most - 1)}…` : k.title;
  return k.workspace ? `this folder's ${title}` : title;
}

/** `.csv`, `.csv and .tsv`, `.csv, .tsv and .txt`. */
export function endingsText(opens: string[]): string {
  const dots = opens.map((e) => `.${e}`);
  return dots.length < 2 ? dots.join("") : `${dots.slice(0, -1).join(", ")} and ${dots[dots.length - 1]}`;
}

/** Why a copy does not run, from its `ViewInfo`: a text, or `{ why }`; with no full stop, for the middle of a line. */
export function whyOf(v: { state: string; detail: any }): string {
  const why = v.state === "consent" ? "it asks for more than you allowed" : String(v.detail?.why ?? v.detail ?? v.state);
  return why.trim().replace(/\.$/, "") || v.state;
}
