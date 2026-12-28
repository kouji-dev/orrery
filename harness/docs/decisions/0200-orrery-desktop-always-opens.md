# 0200 · Orrery Desktop always opens, with your last good setup

**Status.** proposed · 2026-12-28
**Date.** 2026-12-28
**Amends.** [0146](0146-the-app-shell-tabs-layout-keys-machines.md): what `config-ade.toml` does with an unknown key and with a file that does not read

## Context

`config-ade.toml` holds the whole setup, and any mistake in it kept the app closed: a slip in a hand edit, a key of a newer
version, a file cut by a power loss. An empty file was worse: it read as an empty setup, and the next save made that true.

## Decision

1. The window opens with any content in the file.
2. An unknown key is ignored and said once in a notice. The rest applies.
3. Bad TOML, a wrong value, a file that cannot be opened, or an empty file where the setup before held anything is **trouble**. The last setup
   that did read is shown (one copy, `config-ade.last-good.toml`), or the defaults when there is none. A missing file is no
   trouble: that is how to start afresh.
4. The footer says the file, the line, the reason and the time of that setup, until the file reads. **Open the file** opens it.
   **Use that setup** puts the copy back and keeps the bad file beside it. The bad file is never replaced without that press.
5. During trouble nothing is saved, no session is made or deleted, and nothing acts by itself (error reports, updates, a restart of the service).
   When it ends the window reads sessions, then tabs, before it saves again. What runs stays attached, and a tab only the window has stays open.
6. The copy is of the person's file only. A workspace's bad file is skipped and said: a repository could ship a copy. It does not
   stop saves in the person's file, except the open tabs: tabs of its own sessions would be lost.
7. A no is never lost to a slip. An unknown table or top-level key turns error reports and updates off, an unknown key in
   `[feedback]` or `[updates]` that one. **Use that setup** leaves off what the bad file had a changed line about, and says so.
8. A session or a shell with an unknown key in its row does not start: `machin` would run an agent on the wrong computer.

## Consequences

- A typed key that does not exist no longer stops the start. It is only said.
- One copy, no history. The files set aside are not cleaned up.
- The machines of the last good setup still connect: they were the person's a moment ago.
- A value only a newer version knows is trouble, so an older app shows the last good setup and saves nothing.
- A file cut exactly between two rows still reads, with fewer sessions, and is taken as it is.
- A session taken out of the file by hand while it runs keeps its tab, and is in no folder.

## Open questions

- None.
