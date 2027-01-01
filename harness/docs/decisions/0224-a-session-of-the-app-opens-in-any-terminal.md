# 0224 · A session of the app opens in any terminal

**Status.** proposed
**Date.** 2027-01-01
**Amends.** 0161 §1 (who reads `[machines] ssh`: `orrery attach` too, from the person's own file only), 0166 §6 (who
decides a terminal's size: what counts as typing, and who has it once that client leaves)

## Context
The sessions of the desktop app are terminals the node holds, and only the app could show one. Away from the app, over SSH
or in an editor's terminal, the person could see the node's own sessions with `orrery attach` and not the ones they work in.

## Decision
1. **`orrery attach <name>` opens a session of the app, live.** Its bytes pass through to the person's terminal, as `ssh`
   does it, and its keys go back. Orrery draws one first line, one notice and the words at the end. `orrery attach --list`
   says what there is.
2. **No name, `new` and a session's id mean what they meant.** Any other name is asked of the node's terminals: by id, by
   name, then by name in any case. Two with one name are refused with their ids.
3. **The relay first, then SSH.** `<machine>/<name>` goes through the relay when it lists the machine, else over
   `ssh <address> orrery node --stdio` with `[machines.<machine>] ssh`. Only the person's own `config-ade.toml` gives an
   address: one in a repository could run a command. Over SSH only the app's sessions open.
4. **One size, and the last who typed has it.** Attaching takes the size. When the person types in the app, the app has it
   back: the other terminal stops drawing, says where the session is, and a key brings it back. That key is not sent. A
   session is never drawn cut in a terminal.
5. **Reports are not typing.** Focus, the mouse and an emulator's answers leave the size where it is. Only the client that
   has the size answers the questions a program asks its terminal: one question, one answer.
6. **A client that leaves gives the size back** to the last one still there that asked for one.
7. **One key leaves, and it is never sent:** Ctrl+Q, or `[attach] leave` in the person's `config.toml`. The session goes on.
8. **The person's terminal comes back as it was,** however the attach ends: what the shell showed is in the scrollback, and
   every mode a program can set is put back.

## Consequences
- The leave key never reaches the program. One who needs Ctrl+Q there sets another.
- A connection that is lost ends the attach, with what to run next. Nothing tries again: the session goes on in the node.
- With a node from before this, a program's question may be answered twice while the app shows the same session, and the app
  gets its size back only once typed in.
- A snapshot has no images, links or line-drawing sets (0166): those show from what is printed next.
- SSH takes a key, never a password: there is nobody to ask once the line carries the protocol.

## Rejected
- **Drawing the session inside Orrery's own screen, with a status bar.** It takes lines and keys from the program, and a
  second emulator between the two loses what it does not know.
- **The smallest size of all who look, as tmux does.** The app's pane would shrink for a terminal nobody looks at.
- **A prefix key.** Two keys to learn for one action.
- **Attaching again by itself after a lost connection.** What is typed meanwhile would go nowhere, or later.
