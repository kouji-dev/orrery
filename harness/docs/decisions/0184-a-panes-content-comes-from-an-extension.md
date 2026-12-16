# 0184 · A pane's content comes from an extension: the tabs API

**Status.** accepted · 2026-12-15 (the user, in session: "the core should provide an external API ... a tabs API";
"for terminals only, they can remain as they are today, builtin. but for the rest, browser, files, changes etc,
should all be plugins/extensions"; on the API on the board `design/desktop/desktop.dc.html#tabs-api`: "perfect";
"file panes should also display their icons")
**Date.** 2026-12-15
**Amended by.** decision [0192](0192-the-web-pane-is-the-browser-extension.md): §9's extension is `browser`, its pane `browser:page`.
**Amends.** decision [0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md) §3 and §7 (what a pane holds; a
file no longer takes a tab of its own), decision [0178](0178-a-web-page-is-a-pane.md) §5 and §6 (the web page is an
extension's pane, behind a grant), decision [0142](0142-an-extension-view-draws-and-runs-its-logic.md) §4 (a view
may be a pane). Invariant 12 holds: the tab strip, the sub-tab strip, focus and every prompt stay the host's.

## Context

- The desktop app draws three kinds of content itself: a session's terminal, a web page (0178), and a file (a tab
  of its own, 0167 §7). An extension's view sits beside a pane, or takes a whole tab; it cannot be a pane in a group.
- Each new kind of content was core work. Extensions cannot add one, and cannot ask where things are: which tab,
  which folder, whether their pane is open already.
- Each double-pressed file took a tab: a repository's files crowd the strip.

## Decision

1. **The core keeps the tabs and the terminal.** The strip, groups and splits (three panes a tab, one direction),
   dragging, focus and keys, saving `[[tabs]]`, and the session's terminal pane are the app's own.
2. **Every other pane is an extension's.** An extension declares a pane kind in its manifest; the app shows it in a
   tab as it shows a session: grouped, dragged, moved to a tab of its own, saved.

   ```toml
   [pane.editor]
   entry = "views/file.tsx"   # a view (0142), one running copy per open pane
   title = "Files"
   icon  = "file"
   items = true               # the pane holds sub-tabs; the app draws their strip
   once  = "tab"              # at most one of this kind in a tab ("folder": in a folder)
   ```
3. **A pane may hold items: its sub-tabs.** The app draws the strip (an icon, a title, the unsaved dot, ✕), the
   keys and the saving; the extension draws the item shown. An item's icon is the file icon of its title
   unless it names a kit icon.
4. **The model is readable by every view:** `folders()`, `tabs()`, `panes()`, `sessions()`, `folder(id?)`,
   `tab(id?)`, `pane(id?)`; `findPanes({ kind, tab, folder, session })`, `tabOf`, `folderOf`, `sessionOf`. Titles,
   kinds, ids and items only: never another pane's content.
5. **A view changes it through:** `openPane(kind, { props, where: "beside" | "tab", of, side, once })`,
   `openItem(kind, item, { once })` (finds the pane or opens it, then shows the item), `closePane`, `focusPane`,
   `movePane`, `closeItem`, `showItem`. `beside` adds one pane to the tab; a full tab, or a column group, gives it
   a tab of its own. Inside its own pane: `self.setTitle`, `setIcon`, `setBadge`, `updateItem` (its title, icon,
   `dirty`), `save` / `saved`, and `shown` (false while the pane is not drawn: stop the work). Closing an item
   marked `dirty` asks the person first, in the app's own dialog: an extension never vetoes a close.
6. **An extension opens only its own pane kinds.** Another extension's pane is opened through that extension's
   command (`run`, declared under `[requires] ui`, as today).
7. **Buttons in a pane's header come from extensions:** `[action.<id>]` with `on` (`pane:terminal`, or `pane:<id>` of a pane the extension declares),
   `icon`, `title`, `when` (`always`, `session.running`, `session.agent`, `folder.repository`) and `run`, a command.
8. **Saved in `[[tabs]]`:** a pane is `"<kind>"` or `"<kind> <state>"` in `panes`; its items are
   `[tabs.items] "<kind>" = [ids]`, the shown one `[tabs.item] "<kind>" = "<id>"`. A bare `http(s)://` or `file:///`
   address stays valid and is the web extension's pane. Writing these by hand opens the same panes (0003).
9. **The web page, the file editor and Changes move to this API,** as extensions Orrery ships: the web pane (with
   `<WebView>`, a native piece the host draws for an extension granted `[requires] web`), one Files pane a tab with
   a file per sub-tab, and Changes opening its files there.
10. **A pane whose extension is missing or failed keeps its place:** it says why, with Install or Reload.

## Consequences

- A file no longer has a tab of its own: saved `[[tabs]] file = …` tabs are read as a Files pane with that item.
- One running copy of a view per open pane: memory grows with open panes (a VM each, capped at 256 MB). A hidden
  pane must stop its work (`onHidden`).
- A restored extension pane waits for its extension to load; terminals do not.
- An extension's panes update apart from the app. An app older than this decision ignores `[pane]`: an extension
  that needs panes has no way yet to say which app it needs (open question).
- The desktop app only: `orrery --ade` in a terminal has no groups and draws no web page; there the calls are
  refused ("panes are the desktop app's", with `openTab` as the fix), and `[action]` is ignored.
- Rust views get the model and the calls after the JSX ones (the WIT world moves with a later step).
- More of what people see is extension code: a broken Files extension means no file editor until it is repaired.

## Open questions

- A minimum app version in an extension's manifest.
- Nested groups (a row inside a column): not asked, not built.
- An item dragged out of its pane into a pane of its own.
- `when` beyond the four conditions.
