# Backlog

A tab in the desktop app: the tickets of the focused agent's folder, kept in `.orrery/backlog.json` there, each To do,
Doing or Done, with tags; Start types a ticket into the tab's session through the shell command `agent.send`
(the app asks first), Start in a new session opens New session with it as the first prompt (an older app: on the
clipboard), Copy prompt copies it; agents list, add, edit and move tickets through described actions. How to use it: [docs-site/use/backlog.md](../../../../docs-site/use/backlog.md).

- `views/backlog.ts`: the file, the tag rules (`withTags`, `takeTags`), the filter (`byTags`, `tagCounts`), the
  acts (`startAgent`: no session, stopped, plain shell, refused, failed; `startNew`; `copyPrompt`). No drawing.
- `views/actions.ts`: the agents' actions (`backlog.list`, `add`, `edit`, `move`) and `toToml`, which `orrery.toml`
  repeats (`test/actions.test.ts` keeps the two equal).
- `views/state.ts`: the state both drawings share, the tag filter included (the view's own, never saved).
- `views/desktop.tsx`: the desktop: tabs per state, the tag filter row, cards with tags, the ticket page.
- `views/panel.tsx`: the terminal: one state at a time, tags after the title, a Tags field in the form.

Check: `pnpm exec tsc --noEmit` and `pnpm exec vitest run` in this folder.

## Comments

**Comment**, on a ticket's page, opens the app's box on that ticket (`threads`, decision 0217); the thread belongs to the
view's session, and its circle is on the ticket's row and page until it is resolved.

## Limits

- Pressing a ticket's thread in the app's list opens its card, not the ticket. An app from before `threads` has no Comment.
- One file per workspace (the agent's folder); no sync between machines.
- Last write wins when two windows edit the same ticket at the same moment (each save reads the file first).
- Tags are free text: lowercase, trimmed, unique, at most 8 to a ticket, 24 characters each; no colours or rename.
- The terminal has no tag filter and no ticket page: tags show on the row and are typed comma separated.
- Start sends to the focused (or last focused) session only (Start in a new session opens New session and moves the
  ticket when it opens, not when the agent starts; it asks the app `shell.can agent.new.prompt` first, and an app that
  does not say yes gets the folder alone, the text on the clipboard); the ticket moves to Doing only once
  the send was accepted.
- Agents cannot delete a ticket or send one: those stay the person's. A plain shell is caught only where the desktop knows it (`run: null`).
- Notes render as Markdown on the desktop only; the terminal shows their first line.
- Fields the view does not know are kept on save, inside a ticket; other top-level fields of the file are not.
