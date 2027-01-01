// What a move would drop unsaved (decision 0184 §5), and a view tab's session (UX A23): no import but types, so
// `tabs.test.ts` runs it under node.
import type { Lay, Owner } from "./arrange.js";

/** The most names one extension's surfaces have in a question. */
const SAID_MAX = 20;
/** What an extension shares as `unsaved`: the names in it, none when it is no list. */
export const namesIn = (value: unknown): string[] => (Array.isArray(value) ? value.filter((n): n is string => typeof n === "string").slice(0, SAID_MAX) : []);

/** `a.ts`, `a.ts and 2 more`. */
export const theFiles = (names: string[]) => (names.length > 1 ? `${names[0]} and ${names.length - 1} more` : (names[0] ?? ""));
/** `a.ts has unsaved changes.` */
export const unsavedLine = (names: string[]) => `${theFiles(names)} ${names.length === 1 ? "has" : "have"} unsaved changes.`;

/** The titles of the unsaved items in panes `before` holds and `after` does not (none when the move is refused). */
export function unsavedIn(before: Lay, after: Lay | string): string[] {
  if (typeof after === "string") return [];
  const kept = new Set(after.tabs.flatMap((t) => t.panes.map((p) => p.id)));
  return before.tabs.flatMap((t) => t.panes.filter((p) => !kept.has(p.id)).flatMap((p) => (p.items ?? []).filter((i) => i.dirty).map((i) => i.title)));
}

/**
 * `next` (a view's tab shown, `viewIn`) on the session in front in `was`: its focused terminal's, or the one its focused
 * extension pane or its view tab is on. The tab's title names it (`Review · api`). No such session: `next` as it is.
 */
export function viewOnSession(was: Lay, next: Lay, title: string, ownerOf: (session: string) => Owner | undefined): Lay {
  const p = was.tabs.flatMap((t) => t.panes).find((x) => x.id === was.focus);
  const owner = (p && p.kind === undefined ? ownerOf(p.session) : undefined) ?? p?.owner ?? was.tabs.find((t) => t.id === was.shown)?.view?.owner;
  return !owner?.session || owner.gone || !next.shown ? next : onOwner(next, next.shown, title, owner);
}
/** The view tab `tab` on `owner`, which its title names. */
export const onOwner = (l: Lay, tab: string, title: string, owner: Owner): Lay => ({ ...l, tabs: l.tabs.map((t) => (t.id === tab && t.view ? { ...t, view: { ...t.view, title: owner.session ? `${title} · ${owner.session}` : title, owner } } : t)) });
