# Run 30 · What you select, type, or the agent wrote is never lost

Items: `Fmyanch99iiwj` (the user's own report), `Fmy5r1dr7v0`, `Fmy5ohg3vrk`, `Fmyam66a78cnt`, `Fmy5rw61kmg`.

## For the review: look here first

1. Claude Code in a session: drag over text **without** Shift, then `ctrl+c`, then paste. Drag again over several rows.
2. Files: type in two tabs, press the dark/light button. Both texts are there, unsaved. Change one of them on disk from a
   terminal, press Save all: that file asks, the other is saved.
3. With an unsaved file, **Quit** in the tray's menu: it asks.
4. Changes: right-click a file, Discard: the file as it was is in the Recycle Bin.

**To take it out:** revert the commit. Nothing on disk changed its shape.

## 1 · A drag selects until the button is let go (`Fmyanch99iiwj`)

**Cause.** Over a program that reads the mouse, a layer makes the selection. It took nsh's `onPressUp` for the release. nsh
calls it as soon as the pointer is 10 points from the press (`PRESS_SLOP`), the button still down: the selection ended after
about one letter. The moves after it went to the program.

**Fix**, all in `dragStep` (`clients/app/ui/sgr.ts`), so it is tested without a window: an "up" more than 10 points away is
no release (`far`); `onMouseUp` is; a move without a button ends a press whose release nobody heard (outside the
terminal); `take` says when the text is complete. Leaving the terminal while dragging takes what is marked, so `ctrl+c`
works also when the button is let go outside. A program's own drag (Alt held) ended early too, and goes on now.

**Limit:** a program's own drag (Alt) let go outside the terminal is told so only when the pointer comes back.

**Rejected:** hold the pointer for the layer (nsh has no such call); let nsh select under the layer (the program would then get
no click).

**Tests:** `dragStep: nsh's release at 10 points ends no drag; the real one does, once`, `dragStep: let go where nobody hears
it…` (`sgr.test.ts`); `a_drag_over_a_terminal_reading_the_mouse_is_no_click` (`desktop/tests/terminals.rs`). The test kit has
no mouse that drags, so the whole way is tried in the real window.

## 2 · Files and every way out (`Fmy5r1dr7v0`, `Fmyam66a78cnt`, `Fmy5ohg3vrk`)

Paths are below `harness/` unless they start with `docs-site/` or `design/`. `file.tsx`, `files.ts`, `history.ts`, `actions.ts` are in `extensions/views/files/views/`.
Everything here was read in the code. Nothing was run.

### 0. The one source of "unsaved"

Today: **the pane item's `dirty`**, held by the shell (`clients/desktop/ui/arrange.ts:124` `Item.dirty`). A view sets it with `desk.self.updateItem(id, { dirty })` (`file.tsx:267-282`); `unsavedIn` (`clients/desktop/ui/unsaved.ts`) reads it; `askBeforeQuit` (`tabs.ts:354`) asks from it. It stays the one source. Two gaps:

- A surface with no pane (the language servers' Editor, `[surface.editor] place = "tab"`) has no item, so the shell never hears it is unsaved.
- The host does not know, so the update cannot wait and a hung shell cannot be judged.

New: `unsavedNow()` in `tabs.ts` = the titles of the dirty items of every open pane + the names a surface says in its shared value `unsaved`. **Every way out reads this function; the host gets its answer posted** (`orrery.unsaved`). Nothing else counts unsaved files.

Not the source: the drafts of §3. They exist for the moment of a reload only.

### 1. One checked save

#### Root cause
Five writers, each with its own rule:

| Way | Where | Reads the disk first |
|---|---|---|
| ctrl+s, Keep mine | `save` `file.tsx:400-420` | no: trusts the watch |
| Save all, a shown file | `saveOne` 479 -> `save` | no: writes over it while the notice is up |
| Save all, a hidden file | `saveOne` 484-495 | no, and ignores `k.stale`; only the shown file is watched |
| Autosave | 428-446 | yes, then calls one of the above |
| `files.save` | 516-544 | yes, then calls `saveOne` |
| Restore | 459-476 | no: the disk's version goes nowhere |

Also: `save` returns before `base.set` when the tab was left during the write (`path() !== p`, 411), so the kept tab holds an old base and asks later about its own write. `loadFile` drops the node's `code`, so "deleted" cannot be told from "could not read". `history.ts:225` names a copy `${now}-${size}`: same size in one millisecond = one file. `toPrune` (209) can delete the copy just made of the disk's version (2 texts over 5 MB together).

#### Fix

**`files.ts`**, one pure helper; it uses `readTextFile` itself to keep `code`:

```ts
/** What a save of `disk` over a file last read as `base` may do. `ask`: the file changed or is gone. */
export type Check = { do: "write" } | { do: "saved" } | { do: "ask"; there?: string } | ({ do: "refuse" } & Problem);
export async function checkDisk(path: string, base: string, disk: string): Promise<Check>;
```
- text === `base` -> `write`; text === `disk` -> `saved` (nothing to write);
- other text -> `ask` with `there` = that text; missing -> `ask` without `there`;
- now not UTF-8, binary or over 4 MB -> `refuse`: "`a.ts` on disk is no longer text Files can keep a copy of" / "Move that file aside, then save again." (the copy would not be its bytes);
- any other failed read -> `refuse` with the node's why. Never "write anyway".

**`file.tsx`**, one function; `save`, `saveOne`, `restore` and both halves of `autoSave` lose their own reads and writes:

```ts
/** Where a file's text is now: the Editor's signals, or `kept`. Read and written by path, so a tab left halfway is right. */
const held = (p) => ({ doc, base, text, stale }) | undefined
const put = (p, patch: { base?; text?; stale? }) => void   // nothing when the tab is closed

type How = "asked" | "mine" | "quiet";
/** The only write of an open file. */
const write = (p: string, how: How, version?: string): Promise<"saved" | "asks" | "refused">
```
Steps, one call at a time per path (a `Map<path, Promise>` chain: a second ctrl+s runs after the first, with the newer text):
1. `held(p)`; not ok, an image, lossy or over 2 MB -> `refused` (as today). No `version` and not modified -> `saved`.
2. `stale` already and `how !== "mine"` -> `asks`.
3. `disk = toDisk(version ?? text, base)`; `checkDisk(p, base, disk)`.
4. `ask` and not `mine` -> `put(p, { stale: true })`, `asks`. **Nothing written.**
5. `ask` and `mine`, `there` known -> `snapshot(root, p, there)`. Refused inside the session's folder -> `failed`, nothing written. Outside it no history exists: goes on (the notice said so, below). No `there` (deleted) -> goes on.
6. `writing.set(p, disk)` (a Map: today one variable for parallel saves), `saveText`, `writing.delete(p)`.
7. `put(p, { base: disk, stale: false })` wherever the tab is now; `keep(p, disk)`; `compare(p)` if shown.

Callers:

| Way | Call |
|---|---|
| ctrl+s | `write(p, stale() ? "mine" : "asked")`: with the notice up the key is Keep mine, as its words say today |
| Keep mine | `"mine"` |
| Save all, `saveOne` | `"asked"`, **never** `mine` |
| Autosave | `"quiet"`; asks as today, no notice; never makes a deleted file again |
| `files.save` | `"asked"`; `asks` -> the error it throws today |
| Restore | the tab's text to history first (as today), then `write(p, "mine", version)`. The person said yes to the restore already: the disk's version goes to history, no second question |
| Save at close | **does not exist and is not added**; the doc line is wrong (`docs-site/use/desktop-extensions.md:69`). The app's question is Discard / Cancel. If it is ever added it calls `write(p, "asked")` |

- Save all says: `Saved 1 of 2 files. a.ts changed on disk: show its tab to pick a version.` (also when the only file asks and is hidden).
- `staleNotice` keeps its words and buttons. Outside the session's folder it adds: `The disk's version is not kept: it is outside the session's folder.`
- `readChange`: a disk text equal to `toDisk(text, base)` is not `stale` (a save cut by a reload, two panes saving the same text).
- `history.ts`: `let last = 0; const at = (last = Math.max(now, last + 1))`; `toPrune` never drops the two newest (`i >= 2 && (...)`).

**One file, one tab**
- `samePath` (`files.ts:64`): a drive-letter path compares whole in lower case, as `relative` already does (110). `/` and UNC paths stay as written.
- `openInPane` (366): look in the front tab's Files pane for an item with `samePath(openOf(i).path, path)`; found -> its own `id` and `path` are sent (`root`, `line`, `form` from the caller). Tree, Changes, Search, `files.open` and agents all come through here; **Search needs no change** (`run("open-file")`).
- `itemOf` (182) and PANE_SAVE's `path` go through `samePath` to the path the tab holds.

#### States
- Hidden: asks when shown (notice kept in `kept.stale`). Several: each alone, all named.
- Deleted on disk: asks; Keep mine makes it again; Use the disk's shows it is gone, as today.
- No session folder: check and write work, no history, said in the notice.
- 700 wide: the notice wraps, its two buttons are a row of about 200.
- Folder's machine away: `refuse` with the node's why; the text stays.

#### Stays lost / limits
Check and write are two calls: a write landing between them is replaced. Two Files panes on one file keep a text each (the second save asks). Symlinks, 8.3 names, `A.ts`/`a.ts` on a Mac are two tabs. Two folders differing by case only (a Windows folder set case-sensitive) count as one. Doubles saved in `[[tabs]]` stay until closed. The language servers' Editor keeps its own check and has no history: its second ctrl+s still drops the disk's version (its page says it).

### 2. Every way out asks

#### Root cause

| Way out | Today |
|---|---|
| ✕, alt+F4, leader q, Commands, chord | ask (`winbuttons.tsx`, `main.tsx:140`, `wiring.ts:538`) |
| Tray's Quit | `PostQuitMessage(0)` `clients/app/src/window.rs:1151`: the shell never hears |
| cmd+Q, app menu, Dock (Mac) | nsh ends the app: nothing listens to `quitRequest` |
| Update, button and auto | `install_held` -> `apply` -> `quit()` `clients/desktop/src/update.rs:~745-787`: sets `shared.quit`, asks nobody |
| **A view's `run("quit")`** (found) | `wiring.ts:451` -> `quit(true)`, past the unsaved question: the guard sits on two callers, not on the command |
| Log off, shutdown | not asked, stays so |

#### Fix, shell
- `wiring.ts` `case "quit"`: `quitGuard.ask ? quitGuard.ask(() => quit(true)) : quit(true)`. The two outer guards (`main.tsx:140`, `wiring.ts:538`) go. One place, every caller.
- `tabs.ts`: `unsavedNow()`; `askBeforeQuit` uses it, and a flag keeps one quit question at a time. After Discard the sessions question follows as today.
- `winbuttons.tsx`, module level (nsh drops a listener with its component; a module's stays):
  `askQuit = () => (closers.at(-1) ?? (() => post("quit")))("quit")`;
  `on("quit.ask", () => (post("quitHeard"), askQuit()))`;
  in a window, `Application.on("quitRequest", askQuit)` (menu and Dock; typed beside the file's `declare module "nsh/desktop"`).

#### Fix, host
- `Core::ask_quit()`: `shared.quit_asked = Some(Instant::now())`, sends `quit.ask`. Called by the tray's Quit (after `bring_forward(main)`) and by the Mac's key monitor (`watch_keys`, which today lets every Command key pass, `window.rs:~390`): cmd+Q with no other modifier -> `ask_quit()` and the key is taken, so it is asked once.
- `orrery.quitHeard` clears `quit_asked`.
- `pass.tick`: `quit_asked` older than **3 s** -> taken, then
  - nothing said unsaved, or never said (the shell never drew) -> `shared.quit = true`;
  - names known -> the system's own box, through `pass::Sys`: `fn ask_hung(&mut self, text: &str) -> bool` (`MessageBoxW` / `NSAlert`; `Closed`: true): **"Orrery's window does not answer. a.ts has unsaved changes. Quit and drop them?"**, OK / Cancel, Cancel the default. Yes -> quit. Either way logged.
  So Quit always ends in something seen, and never drops a file in silence.

#### Fix, update
`shared.unsaved: Option<Said { names, rev }>`; `None` = the shell never said.

`install_held` gets `ask: Ask { Auto, Press { discard: Option<u64> } }` and one check, `held_back()`, before `verify_saved` and again just before `apply`:

| Said | Auto | Press |
|---|---|---|
| `None` | waits | goes on |
| empty | goes on | goes on |
| names | waits | waits, unless `discard == rev` |

Waits = the state stays `Ready`, `waiting` = the names, `installing` let go, no setup started, `installed.json` not written, the file kept.
- **Button:** `installUpdate(discard?)`; its answer has `waiting` -> the same question (`askDiscard`). Discard -> `installUpdate(rev)`; if another file became unsaved meanwhile `rev` moved, and it asks again. Cancel -> nothing; the download stays.
- **Auto:** no dialog. The updater's existing loop (a nap of at most 5 min, `NAP`) tries again while `mode = "auto"` and it waits. Not at the instant of a ctrl+s: with autosave that would restart the app under the person's hands. `auto_turn` is counted once, not per try.
- `update.tsx`: `installing()` = downloading, or ready **without** `waiting`; `installLabel()` = `Install and restart` while waiting; chip `Update to x.y.z`. Popup: title `Orrery x.y.z is ready`, line `a.ts has unsaved changes. Save it, then press Update now.` (`a.ts and 2 more have`), buttons What's new / Later / Update now. What's new and Settings follow by themselves (they read `installing()` and `installLabel()`).

#### States
- Window hidden or in the tray: brought forward, then asked. Boot screen up: its closer quits at once (nothing can be unsaved).
- Another question showing: the quit question waits behind it (`asking.ts`), the window is in front.
- Several files: `a.ts and 2 more`. 700 wide: dialog and popup have their sizes (`min(440, W - 24)`).

#### Stays lost / limits
Log off and shutdown. A killed or crashed app. ✕ on a hung window still does nothing (the toolkit's button): the tray's Quit is the way out. Mac: Quit from the menu or the Dock with a hung window: Force Quit. Linux: its toolkit runner has no tray. A view that never says `dirty` or `unsaved` is not asked about.

### 3. A reload keeps the text

#### The order, from the code
1. Dark/light: the `orrery.focus` handler puts every channel in `shared.reload` when `theme.look` changes -> `pass.rs` tick -> `View::load` (`views.rs:371`). An extension's update: `rescan` -> `View::refresh` (350) sets `loaded = false` -> the same `load`, same channel, same key.
2. `AppView::load` -> `Surface::start` (nsh-platform-windows `surface.rs:484`): **its first line stops the old one**: the `Engine` is dropped and its `Drop` **joins the old thread** (nsh-engine `lib.rs:1753`). Only then does the new one start. **Old wholly ended, then new.**
3. **The view's `cleanup` does not run.** Teardown frees the graph (`Graph::free_all`, nsh-core `reactive.rs:768`: cleanups are freed, not called). So `file.tsx:699-702` ("Unsaved edits dropped") never shows on a reload, on a pane's close or at the end of the app. The idea's "hand over as Files is taken down", done with `cleanup`, would lose every text.
4. What runs is `Application.on("quit", ...)` of `nsh/desktop` ("a host app removing its view" is named in its contract): `Engine::drop` gives those listeners **200 ms + 20**, then joins (nsh-engine test `quit_listeners_run_and_are_awaited_as_the_engine_stops`). It needs no capability (`runtime/desktop.rs` `quit` is a local list, no desktop command; `VIEW_CAPABILITIES` unchanged).
5. `host.call` in it runs the host's handler on that thread, and `setShared` puts the value in the registry before it returns (`host.rs:1684-1689`). So the value is in the host **before the join, so before the new view exists**. The new view's first `state` answer holds it. **It cannot arrive late.**

On a Mac `AppView::load` goes the same way through its surface; nobody has run it there.

Rejected: handing over at each pause in typing (loses the last second, sends the text to every view all day); not reloading on a look change (the views read their colours as they draw).

#### Fix, Files
Key: `drafts@<paneId>`. Value: `null` or `{ [path]: { root, base, text, stale, caret? } }`, unsaved files only.

- **Hand over:** `Application.on("quit", () => setShared(key, unsaved files or null))`. Skipped while the take-back below has not run: a second reload at once must not write "nothing" over the drafts.
- **Take back:** an effect on `desk.self.id` + `shared(key)`, declared **before** the `asked` effect (603), so the text is in `kept` before the file is shown and the main effect (623) takes it from there instead of reading the disk. For each path still an item of the pane: `roots.set`, `kept.set` (`doc: { ok: true, text: base }`, `mode: "file"`), into `session.open` without being shown. Then `setShared(key, null)`.
  - `changed(p)` then compares with the disk: moved meanwhile -> the tab asks (§1).
  - If the drafts did come after the file was shown: Editor not modified -> `put` them; modified -> the draft goes to local history and a notice says so. `load(p, opened = true)` does not `show` over a modified text.
- **Loud when it failed:** 1 s after the pane is known, an item that says `dirty` with no text here -> `updateItem(id, { dirty: false })` and `Unsaved edits dropped: a.ts` (today's words). The dead `cleanup` (699-702) goes.
- **A closed pane:** its engine stops by the same road, so it hands over text the person just discarded. The host forgets it (contract 5): `rescan` closes the view, joins, then calls `forget_views`, in that order (`views.rs` end of `rescan`).

#### Fix, the language servers' Editor (`panel.tsx`)
- Key `draft` (one surface, one copy): `null` or `{ path, base, text, caret? }`, by the same listener. As it loads: `base` and `text` set, then `path`, `asking` false; the `path` effect (`base.set(undefined); load(p)`) skips its first read for a draft. Its save already compares the disk with `base`.
- `effect(() => setShared("unsaved", dirty() ? [baseName(path()!)] : []))`, sent when it changes. The shell then asks about it on every way out.
- Closing its tab loses nothing today (the surface's view lives on): unchanged.

#### States
Hidden tab: every view reloads, hidden ones too; the same road. Several files: all of them. Deleted on disk: the text comes back and the tab asks. No session folder: `root` travels with the draft. A new version that does not compile: the old one keeps running (`views.rs:load`), text and all.

#### Stays lost / limits
Undo history. A view that hung or crashed (its listener cannot run). A crash of the app: nothing goes to disk. Over about 10 MB of unsaved text at once may pass the 220 ms (an estimate, not measured): then the notice names the files. An extension removed: its views and texts go. The form (preview, Changes) goes back to the text.

### 4. Contract between F and Q (exact)

1. `desk.self.updateItem(id, { dirty: boolean })`: unchanged; F keeps it true to the text.
2. **`setShared("unsaved", string[])`**: a surface with no pane says the names of its unsaved files; `[]` = none. The shell reads `view.shared` and, at its start, `orrery.viewShared`; keeps strings only, `plainLine`d, at most 20 an extension, and only while the extension has a view in `views()`. Not an array -> none.
3. Shell -> host **`orrery.unsaved { names: string[], rev: number }`**: once at start, then when the list of unsaved items changes; `rev` grows by one each time (from the list by pane + item + name, not from names alone).
4. Host -> shell **`quit.ask {}`**; shell -> host **`orrery.quitHeard`**, at once, before any question.
5. **A shared key that ends with `@<paneId>` belongs to that pane: the host forgets it when the pane closes**, after its view has stopped. In `forget_views`: drop `(ext, key)` when a gone view key is `<ext>:<pane>@<id>` and `key` ends with `@<id>`. A reload is not a close.
6. `orrery.update { op: "install", discard?: rev }` -> the state, with `waiting: string[]` while `ready` and held back. (Q only.)

New Files on an older app: 5 is missing, so a discarded text stays in memory until the app ends; all else works (`nsh/desktop` is in both). New app with older Files: 2 and 5 idle.

### 5. Boards

- `design/desktop/desktop.dc.html#updates-popup` (line 828): **one new frame**, `start="update-popup-waiting"`, from the existing popup in `design/ds/orrery/components/bundle.js`: *Orrery 0.31.0 is ready* · *retry.ts has unsaved changes. Save it, then press Update now.* · What's new / Later / Update now.
- Nothing else new: the question is the app's Confirm, the file notice keeps its form, the hung box is the system's.

### 6. Tasks

#### Builder F
Owns: `extensions/views/files/**`, `extensions/crates/orrery-ext-lsp/views/**` and `test/**`, `docs-site/use/desktop-extensions.md`, and **one new file in Q's folder: `clients/desktop/tests/files_unsaved.rs`**. Search: read only.
0. First: the headless test of the order (first in its list). If `Application.on("quit")` is refused in a view, **stop and say so**: §3 stands on it.
1. `files.ts` (`checkDisk`, `samePath`, `openInPane`, `readChange`), `history.ts`, `file.tsx` (`held`, `put`, `write`, callers, drafts), `actions.ts` only where a type moves. A small `views/nsh-desktop.d.ts` in each extension types `Application.on("quit", ...)`.
2. `panel.tsx`.
3. The Limits in the header of `file.tsx` (36-70: "Last writer wins", "Closing ... drops unsaved edits: a notification says which") and of `panel.tsx`.
4. `desktop-extensions.md`: 69 (closing asks **Discard** or **Cancel**; no `enter` save, no `alt+d`), 113-120 (each save reads the disk first; Save all names what asks), 167-169 (a restore keeps the disk's version too), 219 (the Editor is asked about, survives dark/light), 482-486 (the "last writer wins" and "drops unsaved edits, and a notice" text goes; the limits of §1 and §3 come).

Tests:
- `extensions/views/files/test/files.test.ts`: `checkDisk: the same text writes, another asks with what is there, a deleted file asks, a failed read refuses` · `checkDisk: a disk that already holds the text is saved` · `samePath: a Windows path in another case or slash is one file; a / path is not` · `openInPane shows the tab that holds the file under another spelling` · `readChange: a disk equal to the edits is not stale`
- `.../test/history.test.ts`: `two copies of one size in one millisecond are two files` · `the two newest copies are never pruned`
- `clients/desktop/tests/files_unsaved.rs` (the `files_view` way of `files_changes.rs`, plus a disk that takes writes and a `shared` map kept across two starts on one channel): `a_view_that_stops_hands_over_before_the_next_starts` · `a_reload_keeps_the_text_of_the_shown_and_the_hidden_file` · `a_second_reload_at_once_keeps_the_text_too` · `a_disk_changed_during_the_reload_asks` · `a_lost_draft_is_named_and_the_dot_goes` · `save_all_leaves_a_hidden_file_changed_on_disk_and_names_it` · `keep_mine_puts_the_disks_version_in_the_history_first` · `keep_mine_writes_nothing_when_the_copy_fails` · `restore_keeps_the_disks_version` · `a_tab_left_during_its_save_does_not_ask_later` · `autosave_does_not_make_a_deleted_file_again` · `the_language_editor_keeps_its_text_and_says_it_is_unsaved`

#### Builder Q
Owns: `clients/app/src/**`, `clients/app/ui/wiring.ts`, `clients/desktop/**` except `tests/files_unsaved.rs`, `docs-site/use/desktop.md`, `docs-site/extend/views.md`, the board of §5.
1. Host: `Shared.unsaved`, `quit_asked`, `Core::ask_quit`, the two handlers, `forget_views`, `pass.rs` (3 s, `Sys::ask_hung`), `window.rs` (tray, Mac key).
2. `update.rs`: `held_back`, `waiting`, `discard`, the retry in the loop.
3. Shell: `wiring.ts`, `tabs.ts`, `unsaved.ts`, `winbuttons.tsx`, `main.tsx`, `update.tsx`.
4. Docs: `desktop.md` 928-936 (tray), 1744-1765 (popup, auto waits, at most 5 min after the last save), 2041-2045 (add tray, cmd+Q, update, a view's `quit`; keep log off; the hung window). `views.md`: row 193 (`unsaved`, keys ending `@<paneId>`), its Limits. `clients/desktop/CHANGELOG.md`: next section, naming **Files** and the language servers as extensions to update.

Tests:
- `clients/desktop/tests/winbuttons.rs`: `the_trays_quit_is_heard_at_once_and_asks_about_unsaved_files` · `quit_asked_twice_is_one_question` · `a_quit_request_asks_as_the_windows_close_does` · `quit_asked_on_the_boot_screen_quits`
- `clients/desktop/tests/ext_panes.rs`: `a_views_quit_command_asks_about_unsaved_files` · `a_surface_that_says_unsaved_is_named_in_the_question` · `the_host_is_told_what_is_unsaved_when_it_changes`
- `clients/desktop/ui/tabs.test.ts`: the pure half (names checked by type, capped)
- `clients/app/src/pass.rs` (unit, fake `Sys`): `a_shell_that_does_not_answer_quit_is_ended_when_nothing_is_unsaved` · `a_shell_that_does_not_answer_asks_in_the_systems_box_when_something_is` · `a_shell_that_heard_is_not_ended`
- `clients/app/src/host.rs`: `a_shared_value_of_a_closed_pane_goes_with_it_and_a_reload_keeps_it`
- `clients/desktop/src/update.rs`: `an_unsaved_file_holds_back_the_button_and_the_automatic_install` · `discard_covers_only_what_was_asked_about` · `a_waiting_install_goes_on_once_all_is_saved` · `auto_waits_while_the_shell_has_not_said` (no signed file needed: held back stays `Ready`; let through fails on the signature)
- `clients/desktop/tests/settings_updates.rs`: `an_update_that_waits_for_a_save_can_be_pressed_again`

The two can be built apart; only the whole needs both. **In the real window after:** type in Files (shown and hidden) and in the Editor, switch dark/light, read the text; close a dirty pane with Discard; the tray's Quit. The Mac half needs a Mac.

### 7. Against this design

| Attack | Answer |
|---|---|
| Dark/light twice, quickly: the second stop finds an empty view and writes `null` | No hand-over before the take-back ran |
| The reload falls during a save: base old, disk new | A disk equal to the text is not `stale` (§1) |
| Discard, then the text stays in memory for the day | Contract 5; join before `forget_views` |
| ctrl+s pressed twice fast is Keep mine unread | The disk's version is in the history first |
| ctrl+s arrives as the watch puts the notice up | Same |
| Keep mine outside the session's folder: no copy | Said in the notice before the press; refusing would leave no way to save |
| A virus scanner holds the file: the check cannot read | Refused with why, the text stays; today it would have written blind |
| Two saves of one file at once | One at a time per path |
| Save all then prunes the disk's copy | The two newest always stay |
| The shell is busy, not hung, and Quit ends it after 3 s | With unsaved files a box asks; with none nothing is lost (sessions live in the node) |
| The box shows, then the shell comes back with its own question | The box is the only one that acts; the shell's stays, harmless |
| cmd+Q taken by the monitor and by the menu | The monitor takes the key: one road |
| Discard on `a.ts`, meanwhile another `a.ts` becomes unsaved | `rev`, not names |
| Something typed between the check and the setup | Checked again just before `apply`; what is typed in the last moment is lost (limit) |
| An extension claims unsaved files to block updates | The button's Discard goes on; `dirty` could do it already |
| An auto update never comes because a file stays unsaved | The popup says which file; the button goes on |
| Shell restarted by `--dev` | It posts at its start again; the host keeps the last list until then |
| Unsaved text in the host log: `[log] trace` traces shell messages | It writes a name and a size, never the payload (`log.rs:318`) |

Decisions: 0184 §5 holds (the app asks, an extension never vetoes); 0212 holds; no invariant moves; no new decision, unless the user wants `unsaved` and `@<paneId>` written as an addition to 0184.

Not done, on purpose: Save in the close question; a history for the language servers' Editor; drafts on disk (a crash loses them); Search's Replace (it reads and writes by itself, its own item).

## 3 · Changes leaves a way back (`Fmy5rw61kmg`)

All paths are under `harness/extensions/views/changes/` unless said. Lines are of HEAD `1f51fd20`.
Proved on real git 2.45.1 (Windows) in a scratch repository, sections 1 to 5 with a stand-in trash: every case below holds.

No host change is needed: `fs.trash`, `fs.remove`, `listDir` and its `code: "missing"` all exist.

### What real git does today

| Command in the view | Name taken as a pattern | Seen |
|---|---|---|
| `clean -f` (untracked file) | yes, every match | `[id].tsx` untracked: `i.tsx` and `d.tsx` are deleted too, for good |
| `reset -q` (unstage) | yes, every match | `i.tsx` and `d.tsx` unstaged too |
| `restore --source=HEAD --staged --worktree` (dialog) | yes, in the index | the staged text of a neighbour is lost, its file on disk is kept |
| `restore --worktree` (agent, panel), `add`, `add -A`, `rm`, `checkout --ours` | yes, for names git sorts before `[` (digits, capitals) | `[Id].tsx`: the edits of `I.tsx` are gone. `[id].tsx` beside `i.tsx`: only `[id].tsx` (git skips the pattern once the exact name matched) |
| `diff -- <path>` | yes, every match | the diff holds the neighbours' hunks |
| `show HEAD:<name>` | only when the version is absent | exit 0 with a commit's text, or nothing, in place of an error |
| `cat-file -s`, `apply`, `switch`, `check-ignore` | no | |

- So the bucket's text is half right: for lower case Next.js names `restore` spares the neighbour's file, `clean` does not.
- Names starting with `-` are safe already (`--` is there); the agent's `pathsOf` refuses them for no reason.
- A name starting with `:` is read as git's magic: `:!z.ts` selects every other file. Windows cannot hold one, macOS can.

Other losses found on the way, all real:

| Case | Today |
|---|---|
| A repository inside the project (`?? n/`) | Delete removes it with its commits. Discard says "Discarded" and does nothing (`clean` skips it, exit 0) |
| A submodule or an added repository (` M n`, `A  n`, **no slash**) | Delete removes it the same way |
| A file replaced by a folder (` D a`, `?? a/x`) | Discard deletes the folder and what it holds, exit 0 |
| `git rm --cached a`, still on disk (`D  a`, `?? a`, shown as deleted) | Discard writes over the file on disk |
| A rename whose old name is another file | Discard writes over that file |
| A rename of case only (`A.ts` to `a.ts`, Windows) | Discard leaves no file at all |
| `git add -N n`, then the agent's discard | `n` becomes an empty file |
| Copy detection on (`status.renames=copies`) | Discard also resets the file it was copied from |
| ` R new\0old` (a rename noted by `add -N`) | `parseStatus` reads the old name as a row of its own: a wrong path |

### The shape

One look before anything (`look`), one act for each (`deleteFile`, `discard`), one question flow (`controller.ask`).
The way back is the system's trash, not a store of our own (the hint asked to choose one).

#### 1. A folder is never deleted or discarded · 4b. A rename whose old name is taken

**Cause:** `changes.ts:681` sends any row to `fs.remove`, which takes folders whole. `desktop.tsx:626` only looks at
`gone`. A trailing `/` does not tell: a submodule has none. So the disk is asked.

`changes.ts`, in place of `deleteFile` (680-681) and above `discard`:

```ts
export type Problem = { why: string; fix: string };
/** `retry`: the trash could not take the file and nothing changed; ask again, to do it for good. */
export type Tried = Done & { retry?: true };
const missing = (r: Result<unknown>) => !r.ok && "code" in r && r.code === "missing";

/**
 * What a delete or a discard must know first, read from the disk and never from the row: why it cannot run, else where
 * the file is, whether one is there, and its names from the session's folder (git runs there, `LITERAL`).
 */
export async function look(cwd: string, c: FileChange, how: { discard?: boolean; head?: boolean } = {}) {
  const no = (why: string, fix: string) => ({ ok: false as const, why, fix });
  if (how.discard && c.kind === "conflict") return no(`${c.path} has a conflict.`, "Fix the conflict and stage the file, or abort the merge in a terminal.");
  // A copy's source is a file of its own: never touched.
  const from = how.discard && c.kind !== "copied" ? c.from : undefined;
  if (from && !how.head) return no(`${c.path} is a rename of ${from} that is only noted (git add -N).`, "Unstage it first, then discard each of the two files.");
  const p = await exec("git", [QUIET, "rev-parse", "--show-prefix"], { cwd });
  if (!p.ok || p.value.code !== 0) return { ok: false as const, ...failure(p) };
  const prefix = p.value.stdout.replace(/\n$/, "");
  const far = [c.path, from].find((x) => x !== undefined && !x.toLowerCase().startsWith(prefix.toLowerCase()));
  if (far) return no(`${far} is outside the session's folder.`, "Open a session at the top of the repository, then try again.");
  const at = absolute(cwd, c.path.slice(prefix.length));
  const here = await listDir(at);
  if (here.ok) return no(`${c.path} is a folder on disk.`, "Changes deletes and discards files only. For a repository inside the project, open a session in it; to remove the folder, delete it in Files, which sends it to the trash.");
  if ("refused" in here) return { ok: false as const, ...here.refused };
  const old = from?.slice(prefix.length);
  if (old !== undefined && !missing(await listDir(absolute(cwd, old))))
    return no(`${from}, the old name of ${c.path}, is taken.`, "Discard would write over what is there: move that file away first. When only the case of the name changed, rename it back with git mv.");
  // Only git and the disk together say that there is nothing to keep.
  return { ok: true as const, at, path: c.path.slice(prefix.length), from: old, there: c.kind !== "deleted" || !missing(here) };
}

/** The file to the trash, or for good (`forGood`, asked after the trash failed). Git then lists it as deleted, or no longer. */
export async function deleteFile(cwd: string, c: FileChange, forGood = false): Promise<Tried> {
  const l = await look(cwd, c);
  if (!l.ok) return l;
  const r = await onFile(forGood ? "fs.remove" : "fs.trash", [l.at]);
  return r.ok || forGood ? r : { ...r, retry: true };
}
```

- Listing a file fails with "not a directory" (Windows error 267, not "not found"), a missing one with `code: "missing"`:
  one call tells folder, file and nothing. The parent's listing would not do: its case and accents may differ from git's.
- `at` is built from the session's folder and git's own prefix, so `repoRoot` (which answers the session's folder when its
  read fails, and would then name another file) is not used for anything that deletes.
- No menu item is greyed: a greyed item cannot say why. Picking it says the refusal in the dialog's line (`problem`).
- `parseStatus:78` becomes `if ("RC".includes(x) || "RC".includes(y)) from = fields[++i];`, and line 80 adds `from` when `y`
  is `R` or `C`: `unstaged.push("RC".includes(y) ? { path, from, kind: KINDS[y] } : { path, kind: KINDS[y] })`.

#### 2. Names are literal

**Cause:** names go to git as pathspecs. One flag, as `QUIET` is one, on the commands that take paths only:

```ts
/** git reads a path as a pattern: `[Id].tsx` is `I.tsx` too. Not on a commit or a merge: their hooks would inherit it. */
export const LITERAL = "--literal-pathspecs";
```

| Where | Becomes |
|---|---|
| `loadPatch` 476 | `[QUIET, LITERAL, "diff", …]` |
| `stage` 550 | `[LITERAL, "add", "--", …]` |
| `unstage` 557 | `[LITERAL, "reset", "-q", "--", …]` |
| `discard` 264-266 | section 4 (`clean` is gone) |
| `conflicts.ts` `takeSide` | `[LITERAL, "rm", …]`, `[LITERAL, "checkout", …]` |
| `conflicts.ts` `markResolved` | `[LITERAL, "add", "-A", …]` |
| `loadSides` 603, `loadHeadSides` 640 | `[QUIET, "show", spec, "--"]`: `--` makes it a version or an error, never a pattern |
| `actions.ts:73` `pathsOf` | drop `x.startsWith("-")`, and "none a flag" from its comment: `--` and the flag make it safe |

- `stageAll`, `unstageAll` (`-- .`), `discardAll` name no file: unchanged.
- **One line outside this folder**, for `show … --`: `harness/clients/desktop/tests/changes_dialog.rs`, the fake's arm
  `[.., "show", spec]` becomes `[.., "show", spec] | [.., "show", spec, "--"]`. Without leave for it, drop the `show` row
  alone: it only changes what is drawn, nothing is lost.

#### 3. Delete goes to the trash

**Cause:** `changes.ts:681` calls `fs.remove`. Files' way (`files/views/files.ts:507-543`, `tree.tsx:309-330`): trash, and when it
fails the same question again, for good. An extension cannot import another's file, so the words are repeated, and a
test holds them.

```ts
export type Question = { title: string; text: string; yes: string };
/** A host's reason as a sentence: capital first, one full stop. */
const sentence = (why: string) => `${why.charAt(0).toUpperCase()}${why.slice(1).replace(/[.\s]+$/, "")}.`;

/** Delete's question, in Files' words (`deleteQuestion` there); `failed`: why the trash did not take it. */
export const deleteAsk = (c: FileChange, failed?: Problem): Question =>
  failed
    ? { title: `Delete ${c.path} permanently?`, text: `${sentence(failed.why)} The file is deleted for good instead. This cannot be undone.`, yes: "Delete permanently" }
    : { title: `Move ${c.path} to the trash?`, text: "The file goes to the Recycle Bin or Trash, where it can be restored.", yes: "Move to trash" };
```

Said when done: `Moved a.ts to the trash` · `Deleted a.ts`. While it runs: `Deleting…`.

#### 4. Discard: the trash first, then git

**Cause:** `changes.ts:262-267` runs `git clean` or `git restore` at once, and `act` runs at the repository's top, which the node
refuses for a session in a subfolder (`check_exec_cwd`). With the trash first, that refusal would always come after the
file had gone: so git runs in the session's folder, with names from there.

```ts
/**
 * Put a file back as the index has it (the staged part stays); `head`: as the last commit has it, the staged part too, a
 * rename under its old name. The file on disk goes to the trash first; `forGood` skips that, asked after the trash failed.
 */
export async function discard(cwd: string, c: FileChange, { head = false, forGood = false } = {}): Promise<Tried> {
  const l = await look(cwd, c, { discard: true, head });
  if (!l.ok) return l;
  const fresh = c.kind === "untracked" || c.kind === "added" || c.kind === "copied";
  // For good, git writes over a file it knows; a new one it does not know is deleted.
  if (l.there && (!forGood || fresh)) {
    const r = await onFile(forGood ? "fs.remove" : "fs.trash", [l.at]);
    if (!r.ok) return forGood ? r : { ...r, retry: true };
  }
  if (c.kind === "untracked") return { ok: true };
  // A new file only leaves the index: `restore --source=HEAD` fails before the first commit.
  const how = fresh ? ["reset", "-q"] : ["restore", ...(head ? ["--source=HEAD", "--staged"] : []), "--worktree"];
  const r = await exec("git", [LITERAL, ...how, "--", ...(l.from === undefined || fresh ? [] : [l.from]), l.path], { cwd });
  if (r.ok && r.value.code === 0) return { ok: true };
  const p = failure(r);
  if (!l.there || (forGood && !fresh)) return { ok: false, ...p };
  const where = forGood ? "deleted" : "in the Recycle Bin or Trash";
  return { ok: false, why: `${c.path} is ${where}, but git could not finish: ${p.why}`, fix: forGood ? p.fix : `Discard it again, or restore it from there. ${p.fix}` };
}
```

- Git that failed after the move leaves the row as deleted (`D`), so **Discard changes** on it is the retry: it finds nothing on
  disk, and git runs alone. Proven with a held `index.lock`.
- `discardAsk` (270-276) is replaced, and stops carrying `run`:

```ts
/** The version only the index holds: staged, then the file changed or deleted again. A discard to the last commit loses it. */
export const stagedApart = (c: Changes, path: string): FileChange | undefined =>
  c.unstaged.some((x) => x.path === path && x.kind !== "untracked")
    ? c.staged.find((x) => x.path === path && x.kind !== "deleted" && !(x.added === 0 && x.deleted === 0))
    : undefined;

export function discardAsk(c: FileChange, s: { there: boolean; staged?: FileChange; failed?: Problem }): Question {
  const fresh = c.kind === "untracked" || c.kind === "added" || c.kind === "copied";
  const back = `${c.path} goes back to its last committed version${c.from && !fresh ? `, under its old name ${c.from}` : ""}.`;
  const lost = s.staged ? " You also staged another version of it: that one is not in the file, and is lost." : "";
  if (s.failed)
    return { title: "Discard the changes permanently?", text: `${sentence(s.failed.why)} ${fresh ? "The file is deleted" : "Its edits are lost"} for good instead.${lost} This cannot be undone.`, yes: "Discard permanently" };
  const text = !s.there
    ? c.kind === "deleted" && s.staged?.kind === "added" ? `${c.path} is new, and already deleted from disk: it leaves the list.` : back
    : fresh ? `${c.path} is new: it goes to the Recycle Bin or Trash, where it can be restored.`
    : `${back} The file as it is now goes to the Recycle Bin or Trash first, where it can be restored.`;
  return { title: "Discard the changes to this file?", text: text + lost, yes: "Discard" };
}
```

Every question, word for word:

| Case | Text (title "Discard the changes to this file?", button **Discard**) |
|---|---|
| Edited | `a.ts goes back to its last committed version. The file as it is now goes to the Recycle Bin or Trash first, where it can be restored.` |
| Renamed | `b.ts goes back to its last committed version, under its old name a.ts. The file as it is now goes …` |
| New | `n.ts is new: it goes to the Recycle Bin or Trash, where it can be restored.` |
| Deleted | `a.ts goes back to its last committed version.` |
| Staged, new, deleted on disk | `n.ts is new, and already deleted from disk: it leaves the list.` + the staged line |
| Staged text that differs, added at the end | ` You also staged another version of it: that one is not in the file, and is lost.` |
| No trash (title "Discard the changes permanently?", button **Discard permanently**) | `<why>. Its edits are lost for good instead. This cannot be undone.` · new: `<why>. The file is deleted for good instead. This cannot be undone.` |

Said when done: `Discarded the changes to a.ts: the file as it was is in the trash` when one went there, else
`Discarded the changes to a.ts`. While it runs: `Discarding…`.

#### The question flow, once: `controller.ts`

Returned from `controller()` beside `run`; `look` and the types come from `./changes`.

```ts
  /**
   * A delete or a discard, as Files does it: what cannot run is refused before the question, and a trash that could not
   * take the file brings the question again, to do it for good. It acts in the folder it asked about.
   */
  async function ask(
    c: FileChange,
    how: { look?: { discard: boolean; head: boolean }; question: (there: boolean, failed?: Problem) => Question; act: (dir: string, forGood: boolean) => Promise<Tried>; label: string; done: (trashed: boolean) => string },
    show: (q: Question & { run: () => void }) => void,
  ): Promise<void> {
    const dir = cwd();
    if (!dir || busy()) return;
    const seen = await look(dir, c, how.look);
    if (cwd() !== dir) return;
    if (!seen.ok) return problem.set(seen);
    const put = (failed?: Problem) =>
      show({
        ...how.question(seen.there, failed),
        run: () => {
          const got: { again?: Problem } = {};
          const act = async () => {
            const r = await how.act(dir, !!failed);
            if (!r.ok && r.retry) got.again = r;
            return r;
          };
          void run(how.label, act, how.done(seen.there && !failed)).then(() => {
            if (!got.again || cwd() !== dir) return;
            problem.set(undefined);
            put(got.again);
          });
        },
      });
    put();
  }
```

`controller.ts:41` has its own `Problem`: import the one of `./changes` and re-export it, so there is one.

#### Callers

| Caller | Change |
|---|---|
| `desktop.tsx:238` `deleteOne` | `void g.ask(c, { question: (_t, f) => deleteAsk(c, f), act: (d, good) => deleteFile(d, c, good), label: "Deleting…", done: (t) => (t ? \`Moved ${c.path} to the trash\` : \`Deleted ${c.path}\`) }, confirm.set)` |
| `desktop.tsx:240` `discardOne` | the same with `look: { discard: true, head: true }`, `discardAsk(c, { there, staged: stagedApart(changes(), c.path), failed })`, `discard(d, c, { head: true, forGood })` |
| `desktop.tsx:189` the folder effect | also clears `confirm`, `menu` and `naming`: a question of the last folder must not stay over the new one |
| `desktop.tsx:7` header comment | "discards a file's changes (asked first)" gains "the file as it was goes to the trash" |
| `panel.tsx:194` `discardFile` (the terminal drawing; no app draws it since decision 0195, it must compile and keep the rule) | `g.ask` with `look: { discard: true, head: false }` and its own two texts: `Discard ${f.path}? The file as it is now goes to the trash.` · `${failed.why} Throw away the changes to ${f.path} for good? They cannot be brought back.`; `show`: `(q) => confirm.set({ text: q.text, yes: q.run })` |
| `panel.tsx` `X` (`discardAll`), `x` on a hunk | unchanged: drawn in no app, their questions say it is for good |
| `actions.ts:128` | section 5 |

States: refused before the question (the line at the top, why and fix, closed with its ✕); question; running (the existing notice);
done (notice); no trash (second question); failed (the line at the top). No new component, no new key.

#### 5. What agents call

Only `changes.discard` exists. There is no `changes.delete`: `files.delete` is Files', and stays for good behind `confirm: true`.

```ts
  async discard(i, dir) {
    const files = [...new Set(pathsOf(i))]; // twice in the list is once in the trash
    const { changes, pending } = await changesOf(dir);
    noPending(pending);
    const found = files.map(/* as today */);
    // Looked at all before the first runs: a refusal halfway would leave some thrown away.
    // shortcut: each file is looked at twice, a few git runs a file; hand the first look over if long lists pass 30 s.
    for (const c of found) {
      const l = await look(dir, c, { discard: true });
      if (!l.ok) refuse(l);
    }
    const done: string[] = [];
    for (const c of found) {
      const r = await discard(dir, c);
      if (!r.ok) {
        const before = done.length ? `Discarded ${done.join(", ")}, then stopped. ` : "";
        refuse(r.retry ? { why: `${before}${c.path} was not discarded: ${r.why}.`, fix: NO_TRASH } : { why: before + r.why, fix: r.fix });
      }
      done.push(c.path);
    }
    return { count: done.length };
  },
```

`NO_TRASH`: `An action discards only what the trash can take back, and only files of the session in front: focus this session in
the app and run it again, or leave the file and tell the person.`

| Situation | Answer |
|---|---|
| The asking session's folder is in front | the trash, then git; `{ count }` |
| Another folder is in front, or none | nothing changed, the refusal above (the host refuses `fs.trash` outside the folder in front) |
| A drive with no trash, a file too large, a file held open | the same refusal. Never for good, and no flag for it: an agent has its shell |
| The window is closed | the app refuses the call before the view sees it (code 4), as today |
| A file deleted on disk | git alone puts it back: needs no trash, works in any session |
| A folder, a conflict, a noted rename, a path outside | refused before the first file |
| Git fails after the move | an error that says the file is in the Recycle Bin or Trash |

`actions-spec.ts:72`, then `orrery.toml` from `toToml()`: `Puts the given files back as the index has them. The file as it was goes to
the Recycle Bin or Trash first; an untracked file only goes there. Refused, with nothing changed, when the trash cannot take a file
(the session is not in front, a drive with no trash), and for staged changes, conflicts and folders.` + CALL

### Docs, in the same change

`docs-site/use/desktop-extensions.md`

- 24: `open, rename, delete or discard one` stays.
- 183-185, after "The last two ask first.": `**Delete** sends the file to this computer's Recycle Bin or Trash, as Files does.`
- 186-188 become: `**Discard changes** puts the file back as the last commit has it, staged edits included, a renamed one under its
  old name. The file as it was goes to the Recycle Bin or Trash first; a new file only goes there. Where the trash cannot take it
  (a session on another machine, a drive with no trash, a file too large for it or held open), nothing changes and the question comes
  again, to do it for good. The same for Delete.`
- New bullet after "Changes compares with the last commit only" (551), **Delete and Discard in Changes**:
  - Files only: a repository inside the project, a submodule or a folder that took a file's name is refused. Delete it in Files.
  - Only inside the session's folder: a session in a subfolder refuses the files above it.
  - Refused on a conflict, and on a rename whose old name is taken. A rename that changes only the case of a name counts as
    taken on Windows and macOS: use `git mv`.
  - Text you staged and then changed again is not in the file, so not in the trash: the question says it is lost.
  - Git may fail after the file went to the trash (another git holds the repository): the message says where the file is, and
    Discard again puts the committed version back.
  - The trash keeps what you delete: a file with a secret in it, or a large one, is there until you empty it.
  - Restoring from the trash puts the file over the committed version: your system asks first.

`README.md`: 27-29, 83 (`Discard unstaged edits; the files go to the trash`), 102 (only `stash-drop` cannot be undone; `discard` refuses without a trash),
103 (drop "or a path starting with `-`"), 106 (`Discard all` and a hunk in the terminal panel are for good), 39 (a new file is discarded before the first commit too).

Outside the files given to this item, one sentence for whoever integrates: `docs-site/automate/agents-in-the-app.md` near 53, after the
list, `changes.discard sends each file to the trash first, and is refused when it cannot (its session is not in front).`

No clip: the desktop app is not recorded (decision 0038).

### Boards: `design/desktop/desktop.dc.html`

- Line 431, in the note: "both red, both ask first; Discard changes is off on a conflict" becomes `both red, both ask first and send the
  file to the trash; Discard changes is off on a conflict; a folder is refused with why`.
- After figure 12 (line 1560), a figure 13 in the markup of figure 08 (two or three `p64-scrim` 528 wide, `o-dialog--sm`, title 14/600, Cancel ghost, act
  `o-btn--danger`), head **13 · Changes: Delete and Discard**, status `built`:
  1. Discard the changes to this file? · src/config/queue.ts, edited, with the staged line (that file is the partly staged one on the board).
  2. Discard the changes permanently? · `No trash on this drive. Its edits are lost for good instead. This cannot be undone.`
  3. The refusal line of a folder: the error notice, why, then its fix in `--ink-2`, and ✕.
  Caption: `Delete has the words of Files’ (08). A rename says the old name it returns to.`
- Line 1571's limit gains `Changes the same, for Delete and Discard`.
- `design-system/components/bundle.js` is unchanged (its menu only says "Asks first").

### Tests

Written and compiled by the builder, run once by the main agent.

**`test/real-git.ts`** (new, no test): `home`, `env`, `git`, `real` moved out of `conflicts.test.ts:18-46`, which imports them. `real` gains `listDir` (a real
folder; `code: "missing"` on ENOENT) and `run` for `fs.trash` (moves into `home/bin`, or fails when told) and `fs.remove`. Its `exec` refuses a `cwd`
outside the folder the test gives, as the node does.

**`test/discard.test.ts`** (new, real git)

- `leaves I.tsx alone when [Id].tsx is discarded, by the dialog and by an agent`
- `leaves i.tsx alone when the untracked [id].tsx is discarded`
- `stages, unstages, diffs and takes a side of [Id].tsx only`
- `discards and stages a file named -x.ts`
- `the file as it was is in the trash, and the committed version is back`
- `refuses a repository inside the project, a submodule and a folder in a file's place, for Delete and Discard, and nothing moves`
- `refuses a rename whose old name is taken, and the other file keeps its text`
- `a rename goes back to its old name, the new file in the trash`
- `never touches the file a copy was made from`
- `a file untracked with git rm --cached goes to the trash before git writes over it`
- `a new file is discarded before the first commit, and one noted with add -N keeps its text in the trash`
- `with no trash nothing changes and the question comes again; for good, git alone puts it back`
- `git that fails after the move says the file is in the trash, and a second discard ends it` (`index.lock`)
- `a session in a subfolder discards its own file and refuses one above it` (a decoy at `web/web/a.ts` stays)
- macOS and Linux only (`it.skipIf(win32)`): `a file named :!z.ts is one file`

**`test/changes.test.ts`**: `reads a rename noted by add -N as one row`; `stagedApart names a version only the index holds` (`MM`, `AD`, `RM` with no line changed,
`D` with `??`). Rewritten for the new calls: 221 (delete through `fs.trash`), 260-275, 285, 296-321 (`show … --`), 392-407 (moved to real git), the `loadPatch` keys.

**`test/dialog.test.ts`**: `asks in Files' words, then to delete permanently with why`; `says what a discard does for an edited, renamed, new and deleted file`;
`says when a staged version is lost`. In place of 114-124.

**`test/idle.test.ts`** (it has the controller's harness): `a trash that fails brings the question again, and yes then does it for good`; `a refusal shows before any question`;
`a folder change between the question and yes never acts in the new folder`.

**`test/actions.test.ts`**: `discard sends each file to the trash, once even when named twice`; `with no trash it changes nothing and says why`; `stops at the first
that fails and names what was done`; `a folder in the list refuses before the first runs`. Changed: 64, 57 (flag), 71-75, 148 (`--all` now reaches git as a name, after `--`).

By hand in the running app: a real Recycle Bin (restore from it once), a session in a subfolder, the second question on a `subst`ed or network drive.

### Order

1 (with `parseStatus`), 2, 3, 4, 5, then docs and boards. Each leaves the view whole.

### The design attacked

| Attack | Result |
|---|---|
| Trash first, then git refused for a session in a subfolder: every discard would lose its file to the trash | Found in the first draft. Git runs in the session's folder |
| `repoRoot` falls back to the session's folder, so `web/a.ts` could name `web/web/a.ts` | Found. The path is built from `--show-prefix`; a failed read refuses. The prefix is not cached: a `git init` in the folder would make it wrong |
| Focus moves to another folder while the question shows | It acts in the folder it asked about; the host refuses the trash there, and no second question shows. The dialog clears the question |
| The row is old: an agent staged, committed or deleted since | The disk is looked at again at yes. What is on disk goes to the trash whatever git says now |
| An agent writes the file between the trash and git (milliseconds) | Git writes over that text. Open today too, and wider. Not closed: no lock exists |
| An agent stages something between the question and yes | That staged text is lost unsaid. Accepted |
| The disk's case or accents differ from git's name, so "nothing there" | The disk is asked by path, not compared by name |
| A path twice in an agent's list | Found: the second would fail after the first. Made one |
| The flag inherited by hooks (`lint-staged` uses patterns) | Found: it is not in `act`, only on commands with no hook |
| `git restore` skips a repository with exit 0, said as done | Refused before |
| A double press on **Move to trash** lands on **Delete permanently** | The dialog closes between the two and the trash must fail first. Files has the same. Accepted |
| An older node without `code: "missing"` (before 0.30.20) | Fails closed: a rename is refused, a deleted file asks the second question |
| A link to a folder reads as a folder | Refused, never followed. Delete it in Files |
| A deleted file whose place holds a broken link | The link is written over. Accepted |

### Not in this fix

- **Stage, unstage and the rest from a session in a subfolder** still run at the top and are refused (Fmyakolxo07yo).
- **Found, for the bucket:** `controller.ts:83` runs `check-ignore -z -- <paths>`, which git refuses (`-z only makes sense with --stdin`). So no folder is ever known
  as ignored, and a build's output wakes a read each second; the test's table hides it. Without `-z`, with `-c core.quotePath=false` and lines, it works.
- Undo in the window, copies of staged text, `Discard all` and hunks through the trash, `files.delete` for agents.

## Built and tried (2026-12-31)

**Differs from the design**
- The popup and the board say "Orrery x.y.z **is ready**", not "is downloaded".
- An unsaved name an extension says is shown with the extension's: `docs: a.ts`. Discard asks again once when the names moved, and that yes is for whatever is unsaved then.
- A newer release downloads with nothing shown while an older one waits, so **Check now** takes that long.
- The menu and the Dock on a Mac go through the host's `ask_quit`; the window comes forward at its next pass (0.5 s at most when hidden).
- A restore keeps the disk's version first, also for a tab with nothing unsaved; if that copy fails, nothing is written.
- `toDisk` is in the language servers' Editor a second time: an extension ships alone and cannot import from Files.

**Found by the reviews and fixed**: a quit asked while the window was minimized on a Mac was never seen; a question about a comment went past the queue of questions;
a quit during the start asked behind the cover; text typed during a restore or a re-read was replaced; each key compared the text of every open tab.

**Found by the tests and the trial, and fixed**
- The language servers' Editor never opened in the desktop app: `ctrl-s` and `ctrl-o` are spelled `ctrl+s` and `ctrl+o` there.
- Enter did nothing in "Restore?": the button that asked still had the keys.
- Local history's copies showed in Changes as new files. Its folder now holds a `.gitignore` with `*`, written with a file's first copy.

**Tried in the real window (Windows, a debug build, its own home)**: a drag over a program that reads the mouse keeps its selection and sends the program nothing, a click reaches it;
two files typed in keep their text and caret through dark to light; the file changed on disk asks; ✕ asks about both and Cancel keeps them; Keep mine and Restore keep the
disk's version; a discarded file is in the Recycle Bin.

**Not tried**: a Mac, a relay machine, the tray's own menu, `ctrl+c` by the keyboard (a posted message cannot hold ctrl; the copy at release was seen, and headless tests cover the
key), a shell that really hangs, a real update.

**Left open**: a view's calls go to the machine of the session focused at that moment (`Fmyb7jpgoip94`); other Files views keep a discarded pane's text in memory until they reload.
