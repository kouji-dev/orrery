# 0212 · A file opens in Files, and a viewer may draw it

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0184 §3 (the extension of a pane draws the item shown), for the Files pane only

## Context
A CSV opens as raw text, and an extension that could draw it has no way into Files: it would need a view of its own with
its own file picker. A pane of its own beside Files was weighed and left: a session, Files and a table fill a tab, and
Files' own list, close and back would lose the file.

## Decision
1. **A file is always an item of the Files pane.** Every way to open one stays as it is. The app picks who draws the
   item shown: Files (Text), or a viewer's copy in the same place. Every other pane draws its own items.
2. **`[opens]` in a manifest** gives a pane the endings of the files it can show: `table = ["csv", "tsv"]`. It is a table of
   its own, since an older Orrery refuses an unknown key of `[pane.<id>]` and only warns of an unknown table.
3. **The app draws the switch,** in the strip of files. Text is one press away, whatever the viewer does.
4. **A press holds for the ending** and is kept in `[layout.open]` of the person's `config-ade.toml`. When it cannot be
   written, it still holds while the app runs.
5. **No choice:** one viewer opens, two do not. The first time an ending opens in a viewer nobody chose, a line says so
   and offers Text.
6. **What a folder brings never decides:** its extension is drawn only by a press, for that file; its `[layout.open]` is not
   read. An installed viewer's choice does not pass to a folder's extension of the same id.
7. **Unsaved text is never behind a viewer.** A file edited here stays Text after its save, until a press.
8. **A viewer gets no right by it.** It reads what its own `[requires]` lists, and changes nothing of the pane.
9. **A viewer that cannot start gives its place to Files,** with the reason. It is tried again on a press, or when its
   extension changes. One being written (`orrery ext dev`) keeps its place and says why.

## Consequences
- One press on one file changes every file of its ending. The footer says it each time.
- A viewer that throws while it runs still reads as running: nothing falls back by itself.
- A second viewer for an ending turns the first one off until a press, when there was no choice.
- One more copy of a view for each Files pane that has such a file, 256 MB at most.
- The kit's `TableView` learns to scroll (`scroll`). `tables` is the first viewer, an extension of its own.
- Orrery Desktop 0.30.21 ignores `[opens]` and `[layout.open]`, with a notice for each.
- Desktop only: panes exist nowhere else.

## Open questions
A viewer that writes the file: the unsaved mark would have two owners. Whole names, patterns and endings with several
dots. A choice for one file alone.
