# A session in a window of its own

Item: `Fmyamwhhik143` (move any tab to a window of its own). Run 1, sessions, is designed to the last name; run 2,
extensions' panes and web pages, to what run 1 must leave ready for it.

Paths are under `harness/` unless they start with `docs-site/`, `design/`, `docs/` or `product/`. `nsh-*` paths are the
crates of Native Shell 0.6.1 as cargo unpacked them (the version the root `Cargo.toml` pins). Code was read on 2026-12-31
in the worktree `improvements`. **Nothing was built or run: every "nsh can" below is read, not seen.** Hence step 0.

## 1. What Native Shell gives

**Verdict.** A session can have its own window with nsh as it is. An extension's pane or a web page cannot, without a
way round (§8). The cause: our views are child windows that the host places, and nsh does not hand out the handle of a
second window.

| Question | Answer | Where |
|---|---|---|
| One JS runtime or several | One. `<Window>` is one more root of the same engine: "the windows share the app's state". No bridge, no copy | `nsh-platform-windows/src/app_window.rs:1-5`, `nsh-core/src/desktop/window.rs:5-7`, `nsh-js/src/window.rs:1085-1202` |
| Shared signals | Yes, the same objects. `currentWindow()` says which window a component is drawn in, `focusedWindow()` which one has the keys; both are reactive | `nsh-js/src/window.rs:1324-1386` |
| In our own message loop | Should work. The window is made on the thread of the main one, first shown by a posted message or after 500 ms, painted by its own messages. nsh's own loop does nothing more than ours | `app_window.rs:67, 248-340`; ours `clients/app/src/window.rs:940-1015` |
| Permission | Refused until the app's capabilities have `windows`. Ours do not, and `<Window>` then throws | `nsh-core/src/access.rs:2372-2417`; `clients/desktop/src/lib.rs:35` |
| Moving a drawn node over | No. The element is made again in the other window. A `Terminal` is drawn by nsh, so it attaches again and gets its screen | plan 60, `clients/app/ui/attach.ts` |
| nsh's own `<WebView>` | Belongs to the window it is made in, and closes with it | `nsh-platform-windows/src/native.rs:884` |
| Our views (`AppView` child windows) | nsh gives no handle of a second window: `hwnd_of` is `pub(crate)`. Way round: a registered native component, whose child window nsh places in whichever window shows it | `app_window.rs:159-164`; `native.rs:512-540, 832-846, 922` |
| Focus and keys | **Text fields: one for the whole app, not one for each window**, and a `Terminal` types through a hidden field. A key typed in any window goes to the field that had the focus last; a field that focuses itself in the main window takes the keys from a session's window. Only views that are no field (`focusable`) keep a focus for each window | `nsh-platform-windows/src/text_input.rs:985-995, 1040, 1674`; `nsh-base/src/term/mod.rs:787`; `keyboard.rs:71-77` |
| Bound keys | **A `keymap.bind` fires in every window** and eats the key. The newest binding wins: a terminal binds its own Esc, arrows and Enter again each time it gets the focus, so an older dialog does not take those; a letter is always taken | `nsh-core/src/keymap.rs:921`; `nsh-base/src/term/mod.rs:312-340` |
| Focusing a view | A `focusable` view calls `SetFocus` on its window, which brings that window up when another of the app is in front. A field does not: it only moves the keys | `keyboard.rs:307-318`; `text_input.rs` `set_focus` |
| Input methods (IME) | Tied to the main window's handle: turned on and off there, a composition finished there. Not known to work in a second window | `text_input.rs:1168, 1189` |
| Close | With `closeOnPress={false}` the app only hears `closePress` and its reason. Closing one never ends the app | `app_window.rs:550`; `nsh-platform-windows/src/window.rs:1208-1215` |
| Place and size | `restoreBounds` keeps them under the window's id and fits them on the screens there are | `nsh-core/src/core/mod.rs:3028-3037, 3202-3222` |
| On top | The attribute `level: "floating"` | `nsh-core/src/desktop.rs:200-213` |
| DPI | Each window follows its own screen; sizes are in points | `app_window.rs`, `WM_DPICHANGED` |
| Minimized | `lifecycle()` follows the main window only | `nsh-platform-windows/src/system.rs:375-420` |
| macOS | The same API over `NSWindow`. Our key monitor there already hears every window of the app | `nsh-platform-macos/src/window.rs:1-8, 1365` |
| Tests with no window | Several windows, their focus, close press, bounds and level are modelled: `window_state(id)`, `press_window_close(id)` | `nsh-testing/src/headless/mod.rs:1275-1305`, `headless/windows.rs` |
| What those tests cannot show | Real focus, a second screen, DPI, child windows, our message loop | same file: one screen of 1920 by 1080 |

## 2. Who is stuck

Someone with two screens and several agents. Every session is in the one window, so the second screen holds a browser
and the agent they wait for is behind a tab. Starting Orrery twice gives two windows with the same tabs, and both write
`[[tabs]]`. The same wish for another agent app: 298 thumbs up on anthropics/claude-code#30154, closed as done on
2026-12-20 (page opened 2026-12-31).

**Done:** right-click a running session's tab, **Move to a new window**. Its agent goes on in a second window: not
started again, same process id, typing goes there. Close that window: the tab is back in its place. Quit Orrery with
both open and start it: both are where they were.

Two judges said "no feature". Our answer: it fails their test only if it is one more way to see a tab. It is a place the
person cannot make today, on a screen Orrery cannot use.

## 3. What others do (pages opened 2026-12-31)

| Who | What it does | Taken |
|---|---|---|
| [VS Code, floating windows](https://code.visualstudio.com/docs/configure/custom-layout) | "Move into New Window" on a tab; "The windows will restore at their location after restart"; "Set Always on Top" in the title bar | All three, in our words |
| [Claude Code Desktop](https://github.com/anthropics/claude-code/issues/30154) | Each window has its own sidebar and split view. Someone complains there that popped-out windows lacked panes the main one has | Not the sidebar: ours is one app with one list. The complaint is our biggest limit, said in the docs (§10) |

## 4. Options (each out of 5)

| | A. `<Window>` in the shell we have | B. A second `AppView` | C. A second process for the tab |
|---|---|---|---|
| Solves it | 5 | 5 | 3: no way back to its place |
| State stays one | 5 | 1: a bridge copies tabs, sessions, settings | 1: two write `[[tabs]]` |
| Cost for each window | 5: pictures only | 2: one more JS runtime | 1: one more app |
| Size of the change | 4 | 2 | 3 |
| Extensions' panes later | 3: needs the way round | 5: a window of our own, handle known | 4 |
| Risk | 3: not proven in our loop | 4 | 4 |
| **Total** | **25** | **19** | **16** |

**A.** What would change it: step 0 fails. Then stop and come back here; B is a design of its own, not a fallback to
write in the same run.

## 5. The smallest complete version

**What a person gets**

1. **Move to a new window** in a session's tab menu and in its pane's `…` menu, and `move-to-window` in Commands (a key
   can be given; none by default). Out of a group, the session leaves the group. It opens at the size its pane had.
2. The window: a bar 32 high that is its title bar (the session's mark, name, folder, what it asks; then **Keep on
   top**, **Back to the main window**, Start or Stop, `…`, and the system's buttons), and under it the terminal. A
   stopped session shows the same placeholder as in a tab.
3. In the main window the tab stays in the strip where it was, dimmed, with a window icon. A press on it brings the
   session's window up. It is never the tab in front.
4. A folder whose sessions are all in windows says so in the middle: "api-fix is in its own window." **Show it**, **Bring
   it back**.
5. Everything that shows a session (the sidebar, Go to, Needs you, a notification, the tray, `orrery.session.focus`)
   brings up the window it is in.
6. **At most 8** such windows. The ninth: "8 sessions have a window of their own already: bring one back first."

**Left out of run 1, on purpose:** dragging a tab out; a group in a window; Orrery's own agent; an extension's pane, a
web page, view panels (Changes, Files) in the window; an extension or an agent asking for a window. Nobody drew the
last one and it opens windows unasked.

**What closes, and what happens then**

| When | Then |
|---|---|
| Its window is closed (button, Alt+F4, taskbar) | The tab is back in its place, behind the tab in front. The session goes on. Nothing is asked |
| Windows logs off (`reason: "system"`) | Nothing is changed, so it opens again as it was |
| The main window is closed | Asks as today; the app ends and takes all its windows. `window` stays saved |
| The main window is minimized | The others stay, and work |
| The session is deleted | Its window goes, its tab too. Undo gives the tab back in the main window |
| The session is stopped, or its program ends | The window stays, with Start |
| Its folder is closed | The window stays: a folder's close is about the top bar |
| The app crashes | The last write counts (300 ms after a change). At worst the tab is in the main window |
| A screen is unplugged | While running, the system moves the window. At the next start nsh fits the kept place on the screens there are |
| Dropped into a group, or picked in a pane's switcher | It leaves its window and is in that pane: a session shows in one pane at a time (`lift`, `arrange.ts:231`) |
| Two app processes show it | As today: both show it, the size is of the one who typed last |

**Setup and state (decision 0003).** In `[[tabs]]`, two new keys: `window = "w1"` and `top = true`. Written by hand they
do the same. `w1` is the lowest number free, so places kept on disk never grow past 8. Where the window stands is runtime
state: nsh's storage, under `<ORRERY_HOME>/state/desktop/`. Without setting that folder nsh writes under
`%APPDATA%\dev.getorrery.desktop`, shared by a dev build and the installed app, and on macOS under nsh's own default id
(`window.rs:526-530` sets none).

The sibling item "The window opens where you left it" is **not** needed first: these windows keep their own place.

## 6. How it is built

**State.** `DeskTab` gains `window?: string` and `top?: true`. One pure function, `keepWindows(was, next)` in
`arrange.ts`, runs in `apply()` beside `mended`, so no move can skip it:

- a tab with `window` has one pane, a session's terminal; else the field is dropped;
- it is never `shown`. When a move would show it, what was in front stays, else the nearest tab of that folder that has
  no window, else none;
- `closeOthersIn`, `closeRightIn` leave it alone; `cycleTab` and `tab-1…9` skip it;
- two rows with the same `window`: the first keeps it.

`apply()` never brings a window up. Only what a person pressed does: `showTab`, `focusPane`, `openSession` and
`showSession` call `front(tab)`. Otherwise `watchFocus` (`shell.ts:521`) would raise a window on its own.

**Which window has the keys** is asked in one place, `app/ui/window-of.ts`:

- `here()`: the state of the window a component is drawn in (`currentWindow().state()`);
- `appInFront()`: any window of the app has the focus. It replaces `windowActive()` where the question is "is the
  person in Orrery" (`session-actions.ts:105`);
- `bindHere(keys, options)`: `keymap.bind`, held only while the window it is drawn in has the focus. **It replaces the 30
  or so direct `keymap.bind` calls in the shell.** Without it, Esc typed to an agent on the second screen closes a dialog
  on the first (when that dialog opened last), and with Machines open there the letter `a` is taken from the agent (`screens/machines.tsx:28`).

**The one field.** Each change of window first takes the field away (`blur()` on any view without the focus does it, in
any window: `nsh-platform-windows/src/mount.rs`, `Command::Blur`), then the terminal of the window in front asks for it.
Without it, a key typed in Settings on the first screen goes to the agent on the second. No field in the main window
focuses itself while a session's window is in front, and the two views that catch the keys (`main.tsx:350`, `Confirm` in
`bits.tsx`) wait too: focusing them would bring the main window up when an agent asks something. Part 2 writes the rule
in `window-of.ts`. Cost: the first key after a change of window can be lost, never misdirected.

**Terminal.** `AgentTerminal` takes one more prop, `win`. Its `wants()` is true only in the window with the keys; so a
main terminal never calls `focus()` while the other window is used. In its own window the main window's screens, view
focus and `keptBehind` do not count. Caret and focus reports use `here().focused`.

**Attach.** Moving makes a new terminal element before the old one is cleaned up, and the old one's late
`terminal.detach` would cut the new stream. `attach.ts` counts the subscriptions of each terminal, by the tab's id (a
terminal's own id repeats from one machine to another): only the last sends `detach`. The window opens at the pane's size, so the grid is the same and the program is not resized.

**Chords and the leader.** The host catches them for every window (`window.rs:955-985`) and sends no window with them.
The shell looks at `appInFront` and the window: `find`, `close` and `keep on top` act on the session's window. Any other
command brings the main window up and acts there. Inside the window the terminal's own keys go to the program
(`catchNow`, `keys.ts:125`).

**The host's loop.** `closes_popup` turns a press or Esc of **any** window into the main window's coordinates and eats
it (`window.rs:746-764, 1004-1010`). It must first ask whether the message's root window is the main one. `sys.focus` in
`pass.rs:341` runs only when the main window is in front, and is caught up when it is again. The tray's
`bring_forward(main)` (`window.rs:1034`) waits for the shell's answer: the main window, or the session's. The view that
has the keys and `orrery.terminal` in view (`notify.rs:343`) name the session of the window in front, so no notice comes
for the agent being read.

**Menus.** `openMenu` has one signal and `MenuHost` is mounted once. Each window mounts one with its own `win`; a menu is
drawn by the host whose window opened it, inside that window's size, and closes when it loses the focus. Only the main
window's rectangles go to the host as `orrery.menus`.

**Messages.** What `say` writes shows at the bottom of the main window. The session's window shows the same line in its
bar, in place of the folder, while it has the focus: a Stop that fails there says so there.

**A repository's file.** `[[tabs]]` of a trusted repository replaces the person's (`ade.rs:1414`). Its `window` and `top`
are dropped by the host: opening the folder must not open windows (pattern "What a repository brings does not act by
itself").

**Windows opened at the start** open after the boot screen, in the tabs' order, with `activate: false`: the main window
keeps the keys. One that fails to open puts its tab back and says why.

## 7. Parts: three builders, no shared file

**Step 0, part 1's builder, before the rest starts (half a day at most).** In a dev window, a `<Window>` with one real
terminal. Type; Esc with a dialog open in the main one; minimize the main one; close; drag to a screen of another DPI;
read private memory with one and three windows. One of the first three fails: stop, write what was seen here, build
nothing. The probe is written (2026-12-31, not run). It also stops when a key typed in one window reaches the other.

| Part | Files, and only these |
|---|---|
| **1. Host** | `clients/app/src/{window,pass,sessions,notify}.rs`, `core/crates/orrery-config/src/ade.rs`, `clients/desktop/src/lib.rs` (`"windows": { "kinds": ["normal"], "levels": ["normal", "floating"], "max": 8 }`, the state folder), `clients/app/ui/attach.ts` and its test |
| **2. State and keys** | new `app/ui/window-of.ts`; `desktop/ui/{arrange,tabs,shell,menus,keybind,keys,session-actions}.ts` and their node tests; the `bindHere` change in every shell file part 3 does not own (`screens/*`, `rail`, `needs`, `groups`, `switcher`, `feedback-dialog`, `boot-screen`, `app/ui/machines.tsx`) |
| **3. Drawing** | new `desktop/ui/own-window.tsx`; `desktop/ui/{winbuttons,strip,pane,panes,main,bits}.tsx`; `app/ui/{terminal.tsx,caret.ts,sdk/ui.tsx}`; new `desktop/tests/own_window.rs`; the boards, first |

**Shared names, fixed now:** `DeskTab.window`, `DeskTab.top`, `keepWindows`, `front(tab)`, `toWindow(pane)`,
`fromWindow(tab)`, `ownTabs()`, `here()`, `appInFront()`, `bindHere()`; the command `move-to-window`; the menu ids
`to-window`, `back`, `on-top`; the event `tray.show { name }`. Part 2 writes `window-of.ts` and the types on the first
day; part 3 draws against them.

**Main agent:** decision, docs, changelog, `product/patterns.md`, vision's index, plan 20's row.

## 8. Run 2: extensions' panes and web pages

Run 1 leaves `window` as a field of the **tab**, not of the session, so nothing saved changes.

1. `Block` gains `window` (`clients/app/src/host.rs:22`). A view's window must sit in the other one. Try in this order:
   ask nsh for a public handle (one line there, `app_window::hwnd_of`); else register a native component per window and
   take its root window. The component itself must not hold the view: nsh sets the visible region of what it places, and
   we set our own to cut menus out of views (`pass.rs:336`).
2. Then, for each window: seen or not, scale, menus, popup and focus in `pass.rs`, which today knows one of each.
3. The view keeps running while it moves: its window is re-parented, not made again.
4. SDK: `pane.window` to read, and `openPane(kind, { where: "window" })`, only within 1 second of a person's press in
   that view. An agent's call is refused with the reason.

Until then `desk.tabs[].window` is there to read from run 1 (`deskOf`, `arrange.ts:577`): `"main"` or its id. Additive.

## 9. Proof

| Test | Where |
|---|---|
| `a_tab_with_a_window_is_never_in_front` · `its_close_puts_the_tab_back_where_it_was` · `close_others_leaves_a_window` · `a_split_brings_it_back` · `two_rows_with_one_window_keep_the_first` · `window_and_top_are_saved_and_read` · `a_ninth_is_refused` | `arrange.test.ts`, `tabs.test.ts` |
| `the_chords_of_a_session_window_are_find_close_and_top` | `keys.test.ts` |
| `a_late_detach_leaves_the_new_stream` | `attach.test.ts` |
| `esc_in_another_window_leaves_the_popup` · `a_press_in_another_window_leaves_the_popup` | `window.rs` |
| `a_view_takes_the_keys_only_with_the_main_window_in_front` | `pass.rs` |
| `tabs_keep_window_and_top` · `a_repository_opens_no_window` · `window_on_a_group_is_set_aside_with_a_notice` | `ade.rs`, `sessions.rs` |
| `moves_types_and_comes_back` · `opens_again_after_a_restart` · `keep_on_top_sets_the_level` · `its_menu_is_drawn_in_it` · `a_deleted_session_closes_it` · `a_stopped_one_has_start` · `keys_typed_there_do_not_reach_a_dialog_here` · `keys_typed_here_with_settings_open_do_not_reach_a_window` · `needs_you_brings_it_up` · `a_folder_with_only_windows_says_so` | `desktop/tests/own_window.rs`, headless |
| By hand, real window, one session of a shell and one of an agent: two screens, 100 % and 150 %; unplug one; log off and on; the main one minimized while typing; an input method (Japanese) in the second window; Narrator reads the title and the buttons | written in the run's report |

| Target | How it is measured |
|---|---|
| From the press to the first frame with the screen in it: 250 ms at most | time stamps in the trace, median of 10 |
| Program not started again, no resize | same process id; a shell that prints on `SIGWINCH` or its size prints nothing |
| At most 30 MB more private memory for each window, at 1280 by 800 and 150 % | 1, 2 and 4 windows. Reckoned: two pictures of 9 MB, plus the nodes |
| No CPU for a window at rest; nothing at all with none open | 60 s idle, before and after |
| A key shows as fast as in the main window | the existing echo measure in both |

**Boards first**, in `design/desktop/desktop.dc.html`: `tabs-own-window` (running, and on top), `tabs-own-window-asks`,
`tabs-own-window-stopped`, `tabs-own-window-narrow` (360 wide: name, then `…` and the system's buttons), `tabs-in-window`
(the dimmed tab, and the folder with nothing else); `tabs-tab-menu` and `tabs-pane-menu` change. They say "not built"
until it is.

**Docs:** a new part of `docs-site/use/desktop.md` after "Tabs, panes and groups", with Limits; `window` and `top` in
`reference/config-keys.md`; `move-to-window` in the Keys table. `node scripts/site/build-docs.mjs` after. Clip: none, the
pipeline does not record the desktop app.

**Changelog:** "Move a session to a window of its own, on your second screen: right-click its tab, **Move to a new
window**. It keeps running, **Keep on top** holds it over other apps, closing it puts the tab back, and it opens again
where it was. Sessions only: web pages, Files and Changes stay in the main window. Before going back to an older version:
it shows those sessions as tabs again."

## 10. Limits, for the docs

- A session only, one to a window, 8 at most. Its Changes and Files are in the main window: bring it back to see them.
- Dialogs, questions with no session and most messages show in the main window.
- Keep on top holds over other apps, not over one that is full screen.
- "Close all windows" on the taskbar puts the tabs back before the main window asks: they open as tabs next time.
- It cannot be used to watch one session twice, or in two apps with two sizes.
- Windows first. macOS shares the code and is not said to work until someone tried it there. No Linux app.

## 11. Decision needed: draft, proposed, next free number

> **A session can have a window of its own.** Proposed. Amends 0163 (one window), 0167 §3 and §4 (a tab may be in
> another window; `[[tabs]]` gains `window` and `top`), 0179 (a tab of a folder that its strip marks and does not show).
>
> 1. A tab with one session can be moved to a window of its own by a person, never by an agent or an extension.
> 2. It is the same app: one list of sessions, one state, one process. The window has no sidebar and no tabs.
> 3. Closing it gives the tab back. It never stops a session and never asks.
> 4. That it has a window is setup, `[[tabs]] window` and `top`. Where it stands is state.
> 5. A repository's file opens no window.
> 6. The bar, the buttons and the menus of the window are the app's (invariant 12 holds).
> 7. Extensions read which window a tab is in. Asking for one waits for its own decision.
>
> Open: a group in a window; an extension's pane; whether the main window may be closed while others stay.

Invariants: none moves. 0141 keeps one client. 0178 and 0184 are untouched until run 2. The site's "one window" stays
true by default; its text does not change.

Pattern to add: **Which window has the keys is asked in one place** (`window-of.ts`).

## 12. Attacks on this design, and what changed

| Attack | Answer |
|---|---|
| `<Window>` throws: the shell never had the permission | Found in nsh's access check. Now in part 1, and the first line of step 0 |
| Keys bound in the main window fire in the other | The worst one: a typed letter lost, a dialog closed on a screen nobody looks at. `bindHere`, with a test |
| The late detach leaves a frozen terminal | Counted subscriptions, with a test |
| `watchFocus` raises windows by itself when `current()` moves | Raising is only in the four calls a person's press makes |
| One field with the keys for the whole app: a key typed in the main window reaches the agent on the second screen | Found in nsh's text input while writing step 0. The field is taken away at each change of window (§6), with a test |
| Places kept under the session's id grow for ever | Numbers `w1` to `w8`. Cost: a session may open where another one stood. On two screens that is what one wants |
| A dev build moves the installed app's windows | The state folder is under `ORRERY_HOME` |
| A mistake in `window` closes the whole file, so nothing opens | Set aside with a notice, never refused |
| An older Orrery | It ignores the two keys with a notice, and drops them at its next save |
| A restored window takes the keys from the main one | `activate: false`; `activate` is set back to true once shown |
| "Move to a new window" on the only tab leaves an empty main window | The folder's line, with **Bring it back**. Not refused: other folders are there |

**Doubts that stay.** Whether nsh paints and closes well in our loop. Whether an input method works in a second
window: if not, it is a limit to write in the docs. Whether Windows gives the focus back to the right
child when one goes from one window to the other and a web page had it. Whether a session alone, without its Changes, is
enough: the complaint under Claude Code's issue says people notice.

## 13. Way back

Take out the two menu entries and the command. `window` and `top` are still read, checked and ignored, so tabs open in
the main window and no file breaks. `bindHere` and the counted detach stay: both are right with one window.
