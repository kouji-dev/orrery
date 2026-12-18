// What a move would drop unsaved (decision 0184 §5), and a view tab's session (UX A23): no import but types, so
// `tabs.test.ts` runs it under node.
import type { Lay } from "./arrange.js";

/** The titles of the unsaved items in panes `before` holds and `after` does not (none when the move is refused). */
export function unsavedIn(before: Lay, after: Lay | string): string[] {
  if (typeof after === "string") return [];
  const kept = new Set(after.tabs.flatMap((t) => t.panes.map((p) => p.id)));
  return before.tabs.flatMap((t) => t.panes.filter((p) => !kept.has(p.id)).flatMap((p) => (p.items ?? []).filter((i) => i.dirty).map((i) => i.title)));
}

/**
 * `next` (a view's tab shown, `viewIn`) on the session whose terminal pane had the keys in `was`: the tab's title names
 * it (`Review · api`). No such session (an extension pane, a view tab in front): `next` as it is, and none.
 */
export function viewOnSession(was: Lay, next: Lay, title: string): { lay: Lay; session?: string } {
  const p = was.tabs.flatMap((t) => t.panes).find((x) => x.id === was.focus);
  const session = p && p.kind === undefined ? p.session : undefined;
  if (!session) return { lay: next };
  const tabs = next.tabs.map((t) => (t.id === next.shown && t.view ? { ...t, view: { ...t.view, title: `${title} · ${session}` } } : t));
  return { lay: { ...next, tabs }, session };
}
