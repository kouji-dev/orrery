# 0168 · A view opens links when it declares it; Files on any repository session; Ctrl+W; comments from a preview

**Status.** accepted · 2026-12-06 (the user, in session, answering four questions: links "Yes, if declared";
Ctrl+W "Bind it, terminal keeps it"; Files "Any session in a repository"; comments from a preview "A declared
command call"; and: "by default when double click a file that has preview, show that directly even if it has
changes")
**Date.** 2026-12-06
**Amends.** decision [0164](0164-the-desktop-is-sessions-in-folders.md) §6 (Files was the example of an `agent`
view); [0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md) (Ctrl+W is bound by default);
[0143](0143-the-client-runtime-getorrery-app.md) (what a view may reach gains links).

## Context

- The old ADE's Markdown preview opened its links, took comments for the agent, and Ctrl+W closed a tab. The
  desktop app did none of the three: a view had no way to open a URL, the preview had no comment, and Ctrl+W was
  left unbound because every shell and Claude Code's prompt use it to delete a word.
- Files showed only on a session made with an agent in **Run**; a shell in a repository had no file tree.
- A changed file opened on its changes, also a Markdown file, whose preview is what a person wants to read.

## Decision

1. **A view opens a web or mail link only when its extension declares it:** `[requires] ui = ["links"]`, consented
   like any other `[requires]` entry ("open web and mail links in your browser or mail app"). The view calls
   `openUrl(url)`; the host checks the declaration, then the scheme: `http`, `https` and `mailto` only, never
   `file:` or another app's scheme. The shell opens it. Files declares it for its Markdown preview.
2. **Ctrl+W closes the focused pane by default** (0167's close), in every key preset. **A terminal keeps
   Ctrl+W:** with `[keys] terminal` unset, the close command counts as listed there, so the chord goes to the
   program while a terminal has the keys and closes a file tab or a view tab otherwise. A person's own
   `[keys] terminal` replaces that default, `[]` included.
3. **Files shows on any session whose directory is in a git repository** (`shows = "repository"`), a shell or an
   agent, as Changes and Review do.
4. **A view runs another extension's command only when its manifest names it:** `[requires] ui =
   ["run:<name>"]`, consented ("run <name>, a command of another extension"). `run(name, args)` then reaches the
   view that declared the command, with its arguments. The shell's own commands, a command of the caller's own
   extension and `open-file` stay free, as before.
   **A comment written on a Markdown preview joins Review's queue** this way: Files declares
   `run:review.comment` and runs it; Review sends the comment with its others, when the person presses Send.
5. **A file that has a preview opens on its preview**, also when it has uncommitted changes. Its changes and its
   source stay one press away. A file with no preview opens as before.

## Consequences

- An extension that adds `ui = ["links"]` is asked for consent again; until then its links are refused with the
  line to add. The terminal ADE has no way to open a link: it refuses and says to copy the address.
- A person who relied on Ctrl+W doing nothing in a file tab now closes the tab with it.
- Files' tree lists a shell session's folder; its `read` and `write` stay the folders running sessions work in.
- A comment from a preview has no hunk: Review's message names the file and the lines instead.
- Review must be installed for the preview's Comment to show.

## Open questions

- **`open-file` is exempt** from point 4: Search, Changes and the language server ran it before this decision,
  and gating it would refuse every installed extension that opens a file.
- The caller of another extension's command hears that it was delivered, never what the handler made of it.
- Links from a Rust (wasm) view.
