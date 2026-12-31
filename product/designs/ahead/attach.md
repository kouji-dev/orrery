# Open any session of the app from any terminal

Item: `Fmy5n5dh2q2`. Not here: `Fmyammj270hcz` (join a bare `orrery` that runs) and `Fmyanfu6eaekz` (an SSH line that
drops). They can use the list and the leave key of this one.

Paths are under `harness/` unless they start with `docs-site/` or `product/`. `node/` is
`core/crates/orrery-node/src/terminal/`, `cli/` is `core/crates/orrery-cli-core/src/`. The code was read on 2026-12-31 in the
worktree `improvements`. **Nothing was built or run for this design.** What Windows Terminal, the older Windows console, tmux
and each keyboard really send, and what they do with a snapshot, is an assumption until step 0 (§8) has shown it.

## 1. Problem

Someone started `shop` in Orrery Desktop. Now they are in Windows Terminal beside it, or in an SSH line to that computer. The
program runs in the node and not in the window, yet only the window can show it: `orrery attach` knows the sessions of
Orrery's own agent and nothing else.

**Done:** `orrery attach shop` shows the screen of `shop` as it is now, live. What is typed goes to it. `ctrl+space q` leaves,
the terminal is as it was before, and `shop` never stopped. The app gets its own size back.

**Limits taken from the code:**

- The node keeps one size for each terminal, that of the last client that typed (0166 §6).
- A name is only shown; two sessions may have the same one on two machines (`product/patterns.md`, "A session has an id").
- A stopped session has no terminal. Starting one needs its launcher, its account and its saved conversation, and the app does
  that (`product/patterns.md`, "One start of a session").

## 2. What others do

| | Learned |
|---|---|
| `claude attach <id or name>` [1] | A part of the name is enough; a name works only while it runs; `ctrl+z` leaves; leaving never stops it |
| `paradev terminals attach` [2] | Takes a workspace and a terminal; `ctrl+]` leaves; refused in CI; another computer is `ssh -t` and the same command there |
| dtach, ssh | The program's bytes go straight to the outer terminal: its colours, links, mouse and scrollback are the real ones |
| tmux | The server redraws each client. Works at any size, and takes over scrollback, selection and new escape codes |

[1] https://code.claude.com/docs/en/agent-view · [2] https://docs.paradev.com/cli/cli-reference. Opened 2026-12-31. dtach, ssh and
tmux are from general knowledge, no page was opened.

**Choice:** the bytes of dtach, on the snapshot the node already makes (0166 §2), and `ssh -t` for another computer.

## 3. Impact

| | Changes |
|---|---|
| Node | `terminal.attach` may carry a size, and how many lines of scrollback to send; a client that leaves gives the size back; answers and focus reports count for one client only |
| Pipe listener | A client that names no session is let in on a node that holds none, as on the WebSocket (`listener/channel.rs`, the rule in its header) |
| CLI | `orrery attach <name>`, `orrery attach --list` |
| App | No code. It may get the size back without a key (its `terminal.size` handler exists), and its header already says **sized by another client** |
| Config | No new key: `keys.leader` of `config-ade.toml` |
| Docs | `docs-site/automate/serve-attach.md`, `use/desktop.md`, `reference/cli.md`, `automate/wire.md`; a clip |
| Decisions | A new one, proposed. It amends 0044 §7 (what a bare name means), 0166 §6 (who decides a size) and names 0164 |

**Nothing changes for people who use `attach` today.** A node already refuses an id it does not know, with the list of its
sessions (`orrery-transport/src/node.rs:782-803`, 0047). Only `orrery serve` answers any id with its one session, and it is
reached by its own URL or pipe. New: the refusal also lists the terminals. Nothing typed is as before.

## 4. Options (each out of 5)

- **A. Bytes straight through.** The snapshot, then the program's own bytes. When another client's size holds, stop drawing and
  say so.
- **B. An emulator in the CLI**, drawing every change in the alternate screen.
- **C. Each session inside tmux**, attached with tmux.
- **D. Nothing in the CLI: a button in the app opens the command in a terminal.** It still needs one of the above.

| | A | B | C |
|---|---|---|---|
| Solves it | 4: not drawn while the app holds another size | 5 | 2: no tmux on Windows |
| Fits the code | 5: snapshot, stream, ack and resync exist | 3: a second emulator and a renderer | 1: a second owner of every terminal |
| Speed | 5 | 3 | 4 |
| Security | 4: the program writes to the outer terminal, as with ssh | 5: only drawn cells | 4 |
| Simple | 4 | 2 | 1 |
| Easy to undo | 5 | 4 | 1 |
| **Sum** | **27** | **22** | **13** |

## 5. Decision

**A.** The person's terminal stays theirs: its scrollback, search, selection, links and pictures work on the session.

**Given up:** both windows live at two sizes at once. The size follows the person: attaching takes it, typing in the app takes
it back, one key takes it again. B can replace the drawing later without changing the command, the names or the node.

**The leave key is the app's leader, then `q`** (`ctrl+space q`), and not `ctrl+]`:

- In the app `ctrl+space` never reaches the program unless pressed twice, and `ctrl+space q` leaves the window with its sessions
  running. Here it means the same, and takes no key from the program that the app had not taken.
- `ctrl+]` is a command of vim, and on French and German keyboards `]` itself needs AltGr, so the chord may not exist there.
- It is already a setting: `keys.leader`. A Mac that uses `ctrl+space` to change the keyboard language, or a tmux with that
  prefix, changes it once for both.

## 6. Design

### 6.1 What is typed

```text
orrery attach shop             the session shop, on this computer
orrery attach t-5f0c9a1e-01    the same, by its terminal's id
orrery attach --list [--json]  what can be opened
orrery attach                  as today: Orrery's own session
```

**A name is looked up in this order,** on this computer's node. The first line that holds decides:

1. `new`, a URL, `pipe:…`: as today.
2. The id of a terminal (`terminal.list`).
3. The name of terminals that run, exact; then without case.
4. The id of an Orrery session, whole, as today.
5. The name of a `[[sessions]]` row of the person's `config-ade.toml`:
   - `run = "orrery"` with a `session`: today's TUI on that session;
   - else it has no terminal: refused, `shop is not running` · `start it in Orrery Desktop, then try again`.
6. Nothing: refused, with the list.

- **A part of a name is never enough.** `orrery attach pay` with `payments` running is refused with `payments` in the list. Text
  typed in the wrong agent costs more than four letters.
- **Two of one name** (a name kept in the app and one started by hand, or an agent and a shell of one tab): refused, each with its id, program,
  folder and start. No question is asked, so that a script and a person get the same.
- **The start of an id is not enough either.** The node compares whole ids today, and the list prints them to copy.
- **A name with `/`** is read as `<machine>/<session>` (0044). `orrery attach` looks for a terminal of the whole name first, and
  only then for a machine. A name with `:` that is no URL gets the same first look.
- Names are printed through `plain_line`: a session cannot write to the terminal of who lists it.

`--list` prints one row for each: name, state, what it runs, folder, id. `--json` is the array of `{ id, name, kind:
"terminal" | "orrery", state, command, cwd, size?, running }`. A row of the file that has no terminal is listed as `not running`. The
list never starts the node; without one it is `no node is running on this machine` as today, exit 2.

### 6.2 The start

1. Refused before anything is asked, exit 2, with what to do:
   - `ORRERY_TERMINAL` is set: "this terminal is a session of Orrery itself. Open `shop` in the app, or run this in a terminal
     outside". Always, also for another session: `a` in `b` in `a` draws for ever. tmux, VS Code or a Windows Terminal
     started from a session keeps the variable, so the guard can be wrong: the message ends with "or take ORRERY_TERMINAL out of
     this shell's environment".
   - stdin or stdout is no terminal, `-p` or `--json`: "a session's screen needs a terminal"; for text, `orrery attach --list
     --json`.
   - `TERM=dumb`.
   - the node does not list `terminal.attach.size` in `node.info`: "the service is older than this `orrery`". First way out: open
     Orrery Desktop, which replaces an older service and continues its sessions (0180). Second: `orrery node down` and
     `orrery node up`, **which ends the sessions**; the message says so.
2. Connect to the node's pipe. `served_by_this_user` runs first, as today. `Hello` names the client and carries **no `draws`**:
   with it the node would count this client as one that can answer a consent, and wait for it (`frame.rs:73-76`). When the
   node holds an Orrery session, its past events come first: they are read and thrown away before the first screen.
3. Print one line, `shop · ctrl+space q leaves, it goes on running`, then push what is on the screen up into the scrollback (as
   many line breaks as there are rows), cursor home. The person's own history stays.
4. Take the console (§6.3), ask `terminal.attach { terminal, v: 2, size, tail: 500 }`.
5. Write the snapshot without its first two bytes. They are `ESC c`, a full reset, which clears the scrollback of some terminals. `cli`
   refuses to draw a snapshot that does not start with them. Then live bytes, each acknowledged after it is written.

A full-screen program (Claude Code's full screen, vim, htop) is in the snapshot: it goes to the alternate screen, draws the cells and
sets the modes. It is drawn at once, and again by the program itself when the size changed.

**The snapshot asks for the alternate screen with `CSI ? 47 h`** (`node/screen.rs`), and Windows Terminal only knows `1049`
(`DispatchTypes.hpp` of microsoft/terminal, opened 2026-12-31). Written as it is, vim would be drawn over the person's own
history. The CLI replaces that one sequence by `CSI ? 1049 h`. The text of a cell cannot hold an escape, so it is found once or
not at all.

### 6.3 The parts and what each owns

| Part | Where | Owns |
|---|---|---|
| Console | `orrery-platform/src/console.rs`, `unix.rs`, `windows.rs` | Raw input as bytes, the size, putting the terminal back |
| Leave key and restore text | `cli/cmd/attach/keys.rs`, `restore.rs` | Reading the leader in a byte stream; the text that undoes the program's modes. Pure |
| Names | `cli/cmd/attach/names.rs` | §6.1, pure: takes the lists, gives one target or a refusal |
| Session on a terminal | `cli/cmd/attach/terminal.rs` | The loop between console and node |
| Size and answers | `node/size.rs`, `node/signals.rs`, `node/mod.rs` | Who decides the size and who may answer the program |

`cli/cmd/attach.rs` becomes `cli/cmd/attach/mod.rs` by a move; what it does today does not change.

**The interfaces, fixed before the work is split:**

```rust
// orrery-platform: Os::console()? -> Console; Drop puts the modes back
pub enum ConsoleEvent { Bytes(Vec<u8>), Resized { cols: u16, rows: u16 }, Closed }
impl Console {
    pub fn size(&self) -> io::Result<(u16, u16)>;
    pub fn next(&mut self, wait: Duration) -> io::Result<Option<ConsoleEvent>>;   // on a thread of its own
}

// keys.rs
pub enum Key { Send(Vec<u8>), Leave, Unknown }
impl Leader { pub fn parse(chord: &str) -> Result<Self, String>; pub fn read(&mut self, bytes: &[u8]) -> Vec<Key>; }

// restore.rs
pub fn restore(rows: u16) -> String;

// names.rs
pub fn find(asked: &str, terminals: &[TerminalInfo], sessions: &[SessionInfo], rows: &[ade::Session]) -> Result<Found, Refusal>;
```

```jsonc
// orrery-proto terminal.rs: two optional fields, and "terminal.attach.size" in node.info's requests
{ "t": "terminal.attach", "terminal": "t-…", "v": 2, "size": { "cols": 120, "rows": 40 }, "tail": 500 }
```

`size` means "the person is here": this client is the one that decides from now on, the terminal is resized, and the snapshot is
made after it, under the one lock. Without `size` nothing changes: the app sends none.

`tail` is how many lines of scrollback come with the snapshot, 500 at most and by default (`SNAPSHOT_TAIL_LINES`). It is kept
for the resyncs of this subscription: after the first screen they carry 0. Otherwise every "press a key to use it here", and on a slow link every
1 MiB the client is behind, would write the same 500 lines into the person's own scrollback again.

### 6.4 One size, two windows

| What happens | The terminal here | The app |
|---|---|---|
| Attach | Its size, drawn | Drawn at that size, **sized by another client** |
| Someone types in the app | Stops drawing. Cleared, one line: `shop is shown at 200 x 50 in the app. Press a key to use it here.` | Its size |
| A key is pressed here | Attaches again with `size`. **That key is not sent** | As in the first row |
| This terminal is resized | `terminal.resize`; it is the one that decides, so at once | Follows |
| Leaving, by the key or a lost line | | **Gets its size back at once** |
| Both have one size | Both draw, both type | The same |

- New in `SizeRule::gone`: when the one that decides leaves, the last of the others that asked for a size decides. Today the size
  stays that of a client that is gone, until somebody types. It answers the new size, as `ask` and `typed` do.
- **Attaching again is not leaving.** The node ends the old subscription of a connection that attaches again and tells the size rule it is
  gone (`node/mod.rs:580-583`). With the line above, a key pressed here or a reload of the app would hand the size to the other window and take
  it back. So the new subscription of the same connection takes the size and the turn of the old one; `gone` gives back only
  when the connection has none left.
- **A narrower window cuts what is on the screen.** The node's emulator drops the columns to the right and does not wrap them. Attach at 40 columns to a
  shell of 120, and the app shows the cut lines too, until something draws them again. Agents redraw on a new size; the past
  output of a plain shell does not come back.
- **While it is not drawn, bytes are still acknowledged** and thrown away: the next attach brings the screen.
- Larger is not drawn either: a line that wraps at column 100 wraps elsewhere in 120 columns.
- A terminal smaller than 20 x 5 is attached and asked at its size; a program that cannot draw there says so itself.

### 6.5 Who answers the program

A program asks its terminal things: where the cursor is, which colours it has. With two windows, two answers come, and the
second is typed into the program as text. Focus reports do harm too: today **any** `terminal.input` moves the size
(`node/mod.rs`, the `typed` call after `only_reports`), so bringing the app to the front is enough to take the size from someone who types
elsewhere.

- `report()` in `node/signals.rs` says which kind it read: **answer** (cursor, status, device, colours, and new: `CSI ? … $ y`, `CSI
  ? … u`, `CSI > … c`, `CSI … t`, DCS), **focus**, or **mouse**.
- Answers and focus reports are written to the program only from the client that decides the size; when nobody does, from the
  oldest one. From another they are dropped, answered `{}`.
- None of the three moves the size. A click does, as today: it is no report.
- A chunk with keys and a report together counts as keys and is written whole.

This also repairs two windows of the app on one session. It is right without `attach`.

### 6.6 Leaving

- **The leader, then `q`.** Twice: it is sent once. Another key after it: nothing is sent, the terminal rings. In a paste
  (`ESC[200~` … `ESC[201~`) it is text.
- The leader is known in the forms a terminal sends: the control byte, `CSI 32;5u`, `CSI 27;5;32~`, and the Windows
  form (`CSI 32;57;0;1;8;1_`). A leader with `alt` is `ESC` and the character. A form cut between two reads waits 50 ms.
- A leader is `ctrl` or `alt` and one character, or `space`: the app's `parse_leader` takes nothing else (`clients/app/src/layout.rs:634`), and
  `Leader::parse` takes the same.
- **Only the person's own `config-ade.toml` is read.** A folder may have one too (`<folder>/.orrery`); it must not move the key that leaves.
- `keys.leader` that does not read: `ctrl+space`, and the first line says so.
- **Closing the terminal, a lost line, a kill: the session goes on.** No message can stop it from here: `attach` has no
  `terminal.close`.
- The restore text, written on leaving, on an error, on a panic (hook before the message) and on SIGTERM and SIGHUP: mouse modes, focus,
  bracketed paste, cursor keys, keypad, the kitty keyboard stack, `modifyOtherKeys`, synchronised output off; origin mode off, line wrap on; scroll region and
  colours reset; cursor shown and its shape reset; alternate screen left, by `1049` and `47`; cursor on the last line. Then `left shop: it goes on running`.
- **`CSI ? 9001 l`, when `CSI ? 9001 h` went through.** A Windows console asks for keys as records with it, at the start of a
  session (`orrery-node/tests/corpus/fixtures/`). Left on, the person's shell gets `CSI …_` for each key. Step 0 looks at whether
  taking it off harms Windows Terminal's own shell.
- The title stays the program's until the shell sets its own.
- SIGKILL cannot do that. `reset` does, and the docs say it.

### 6.7 What ends

| | Said | Exit |
|---|---|---|
| The program ends while attached | `shop ended (exit 1)` after the last bytes | 0 |
| It ended before | "`shop` ended with 1. Restart it in Orrery Desktop." Its last screen is not shown | 2 |
| It is closed in the app | `shop was closed` | 0 |
| The app restarts it | The old terminal ended: as in the first row. It does not follow the new one | 0 |
| The node stops, or answers nothing for 10 s to a key | "Orrery's service stopped", what `orrery node status` is for | 6 |
| `terminal.resync` | Cleared and drawn from the snapshot, with no scrollback (`tail` 0). What was printed during the gap is missing from it | |

### 6.8 Where it runs

| | |
|---|---|
| Windows Terminal, the older console | `ReadConsoleInputW` with VT input, since `std`'s stdin takes `ctrl+z` as the end. A character past U+FFFF comes in two records and is put together (`StdinReplies::read_keys` loses it today); `ctrl+space` is a record whose character is 0, which it skips today. The older console has no 24-bit picture of everything a program sends: what it does not know it ignores or prints |
| Linux, macOS | `poll` and `read` on fd 0, SIGWINCH |
| tmux, screen | Works as a terminal of their size. Their prefix wins. Colours and links are those they pass on |
| SSH into this computer | `ssh -t box orrery attach shop`. The node must run as the same person |
| Another computer from here | `orrery attach box/shop`: when `box` is a `[machines]` row with SSH, **it prints that line and does not run it**. By relay: refused, "not yet" |
| No colour (`NO_COLOR`) | Our own lines are plain. **The program's colours stay**: it was started with its own environment |
| CI | Refused by the terminal check |

### 6.9 Who may attach

- Whoever may use the node's pipe: the same user of the computer. No new right, port, token or file.
- **Trusted:** the node, checked by `served_by_this_user`. **Not trusted:** what the program prints. It reaches the outer terminal as it is, so it can set
  the title, the clipboard (OSC 52) or ask for a colour, as any program run there could. In the app the clipboard has a rule
  of its own; here the outer terminal's rule holds. The docs say it.
- The proof of a session (`ORRERY_SESSION_PROOF`) is neither read nor shown. `--list` prints no environment.
- An agent in a session cannot use it to type into another one: refused by `ORRERY_TERMINAL`. A program that removes the variable
  can, as it can today with `terminal.input` on the pipe. It is a guard against a mistake, not a wall.
- `ssh localhost` inside a session loses the variable. Attaching to itself then draws for ever until the leave key. Stated, not solved.

## 7. Shared patterns

- **New: "One client speaks for a terminal"** in `product/patterns.md`: the client that decides the size is the one whose answers and
  focus reach the program. Used by the app's windows, `orrery attach`, the phone later.
- **Used:** "A session has an id", "One start of a session" (attach starts none), "A text from outside is one plain line", "A wait that ends
  hands over what it waited for".

## 8. Tasks

**Step 0, before any of it: half a day, one throwaway script, no agent CLI, kept nowhere.** In Windows Terminal, the older console, tmux and the
Terminal of a Mac:

1. Print the bytes of the keys of §6.6.
2. Write a recorded output (`orrery-node/tests/corpus/fixtures/`) as a snapshot with `1049`, then the restore text. Look at three
   things: the full screen left the scrollback alone, the 500 lines are there once, and the shell takes `ctrl+space`, arrows, a
   paste and a mouse selection as before.

It stops the work if the shell cannot be left as it was in Windows Terminal: then option B is the one to design. The key
table goes in the console module's header.

**After `loop-b` is merged:** runs there change `node/{mod,pty,wire}.rs`, `orrery-proto/src/terminal.rs`,
`orrery-transport/src/node.rs`, `orrery-platform/src/*` and `cli/args.rs`.

Task 0, by one person, 30 lines: the proto field, the empty files with the signatures of §6.3, the move of `attach.rs`. Then
three at the same time, no file shared:

| | A. Console | B. Node | C. Command |
|---|---|---|---|
| Files | `orrery-platform/src/{lib,console,unix,windows}.rs` | `node/{size,signals,mod,wire}.rs`, `orrery-transport/src/{node.rs,listener/pipe.rs}`, `orrery-node/tests/terminals.rs`, `wire.md` | `cli/args.rs`, `cli/cmd/attach/*`, `orrery-cli/tests/attach_terminal.rs`, the other docs |
| 1 | Raw input, size, resize events | `SizeRule::gone` gives the size back; attaching again keeps it | `names.rs`, `--list` |
| 2 | Putting back on drop, panic, signal | `attach { size, tail }` under one lock, `terminal.attach.size` in `node.info` | `keys.rs`, `restore.rs` |
| 3 | | Kinds of reports, who may answer | The loop, against a fake `Console` and a fake node |
| 4 | | The pipe lets a client in on an empty node | Refusals of §6.2 and §6.7 |

Then, by one: join them, a new decision (proposed), the clip `attach-session` (its row in `docs/plans/20-videos-pipeline.md`), the
pattern. Step 0 can move the default of §6.6; nothing else depends on the key.

## 9. Targets and tests

| | Target | Today |
|---|---|---|
| `attach` to the first full screen, 120 x 40, 500 lines of tail | under 300 ms | not possible |
| Added to a key's way to the program and back, same computer | under 5 ms at the 95th percentile over `terminal.input` alone | |
| 50 MB printed by the program | The CLI stays under 60 MB, `ctrl+space q` works within 200 ms | |
| Attached and nothing happens | 0 % of a core, no timer | |
| Cost for who never attaches | One branch for each `terminal.input` | |

**Must exist:**

- `size.rs`: the one that decides leaves and another gets its size; the last one leaves; `size` on attach wins over who typed;
  the one that decides attaches again on its connection and nobody else hears a size.
- `signals.rs`: each kind of report; cut in two; keys mixed in.
- `terminals.rs`: two clients, one question of the program, one answer; focus from the other one changes nothing; a client without `size`
  behaves as before (the app's messages, unchanged); `tail: 0` holds for the resyncs that follow; an attached client is never asked for a consent.
- `keys.rs`: every form of the leader, `alt` too, cut at each byte; twice; in a paste; a leader of the person's; one of a folder's file is not read.
- `restore.rs`: through `vt100`, every mode a snapshot can set is off afterwards; `9001`, which `vt100` does not model, by its text.
- A snapshot of a full-screen program holds `1049` once and no `47` when it is written; one without holds neither.
- `names.rs`: each line of §6.1, two of one name, a control character in a name.
- `attach_terminal.rs`, the real binary through ConPTY and a Unix pty: attach to a shell, type, leave, the shell answers a second attach;
  a full-screen program; the older service; not a terminal; inside a session; a program that ends; the terminal closed.
- By hand, on the list of `manual-testing`: Windows Terminal, the older console, tmux, `ssh -t`, a French keyboard, the app beside it.

## 10. Way back

- The command is new and stores nothing. Taking it out leaves two fields of `terminal.attach` unused.
- An older `orrery` and an older app work with the new node: the fields are optional. The new `orrery` refuses an older node by
  `node.info`, never by trying.
- The rule on answers (§6.5) is the one change that reaches people who never attach. It is one function; without it the node writes
  everything, as today.

## 11. Risks, and what is open

1. **The size moves under someone.** Two people, or one with two screens, take it from each other with each key. Each one sees why and
   which key takes it. Not solved further: B is the answer if people complain.
2. **The restore list is by hand.** A mode we do not know stays on after leaving. The test covers those of the node's emulator, not those it
   does not model.
3. **What each terminal sends for the leader, and what it does with the snapshot,** is not proven (step 0).
4. **What the snapshot does not hold** (pictures, links, rare modes; 0166) is missing until the program draws it again.
5. **The first Orrery session's events** also come down the pipe when the node holds one, and are thrown away: `Hello` picks a session today.
   A way in without a session at all is left for when it is measured to matter.
6. **A line that dies without a word** (a laptop that sleeps, no hangup): the size stays the CLI's until the system ends the
   connection. Typing in the app takes it back at once.
7. **A narrow attach cuts the lines of a plain shell** (§6.4). On the docs page, under Limits.

**Choices left, with what I recommend:**

| | Options | Recommended |
|---|---|---|
| The leave key | `ctrl+space q`, or `ctrl+]` as others have | `ctrl+space q` (§5) |
| When attaching takes the size | At once; or only at the first key, with "press a key" shown when the sizes differ | At once: who types the command wants to see the screen. The second never cuts a line for a look |
| The first version | All of §6.1 and §6.8; or without the rows of `[[sessions]]` (step 5 of the lookup, `not running` in the list) and without the printed SSH line for `box/shop` | The smaller one. Terminals that run, by name or id, and a refusal with the list give the same to who attaches. The docs hold the SSH line |

## 12. Attacked 2026-12-31

By a fresh agent, by reading. Nothing was built or run. What changed:

- **Wrong:** an unknown id does not open the node's only session; the node refuses it already (§3). An id's start is not
  taken today, so the `cafe` rule is gone (§6.1). F-keys cannot be a leader (§6.6).
- **`47` against `1049`:** a full-screen program would have been drawn on Windows Terminal's normal screen (§6.2).
- **The restore text** lacked `9001`, origin mode and line wrap (§6.6).
- **Attaching again** passed the size to the other window for a moment (§6.4), and wrote 500 lines twice: `tail` (§6.3).
- **Added:** a narrow attach cuts lines (§6.4); `Hello` without `draws`; the guard's false alarms; Orrery Desktop as the way out of an
  older service (§6.2); the leader from the person's file only (§6.6); a line that dies in silence (§11).
- **Step 0** is now a script before the split, and it looks at the screen and the shell, not only at keys (§8).
